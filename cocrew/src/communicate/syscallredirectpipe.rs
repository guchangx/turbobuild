use std::os::windows::io::AsRawHandle;

use tokio::io::AsyncReadExt;
use tokio::io::AsyncWriteExt;

use windows_sys::Win32 as win;

#[derive(serde::Deserialize, serde::Serialize, Clone, Debug)]
pub struct MirrorSysCall {
    pub cid: u32,
    pub api: String,
    pub args: std::collections::HashMap<String, String>,
}

pub static PID_MAP_GRPC_TO_NAMEDPIPE_CHANNEL: std::sync::LazyLock<std::sync::RwLock<std::collections::HashMap<u32, std::sync::Arc<tokio::sync::mpsc::Sender<MirrorSysCall>>>>> = std::sync::LazyLock::new(|| {
    return std::sync::RwLock::new(std::collections::HashMap::<u32, std::sync::Arc<tokio::sync::mpsc::Sender<MirrorSysCall>>>::new());
});

pub fn compiler_redirect_syscall() {

    const PIPE_NAME: &str = r"\\.\pipe\os_operate_request_pipe";
    log::info!("Starting compiler syscall redirect pipe server on {}", PIPE_NAME);

    let rt = {crate::common::COCREW_RUNTIME.lock().unwrap().handle().clone()};
    let rt_ = rt.clone();
    let _ = rt.spawn(async move {
        let mut _counter = 0;
        let rt_ = rt_.clone();
        let makeserver = |first| { 
            tokio::net::windows::named_pipe::ServerOptions::new()
            .first_pipe_instance(first)
            .pipe_mode(tokio::net::windows::named_pipe::PipeMode::Message)
            .access_inbound(true)
            .access_outbound(true)
            .in_buffer_size(65536)  
            .out_buffer_size(65536)
            //.write_dac(true)
            //.write_owner(true)
            //.access_system_security(true)
            .reject_remote_clients(false)
            .create(PIPE_NAME).unwrap()
        };

        let notify = std::sync::Arc::new(tokio::sync::Notify::new());
        let notify_ = notify.clone();
        let mut joinset = tokio::task::JoinSet::new();
        
        for _ in 1..std::thread::available_parallelism().map(|n| (n.get() as f64 * 1.5) as usize).unwrap_or(8).max(32) {
            let notify = notify_.clone();
            joinset.spawn(async move {
                notify.notified().await;
                let server = makeserver(false);
                server.connect().await.expect("waiting failed to connect to named pipe.");
                server
            });
        }

        joinset.spawn(async move {
            let server = makeserver(true);
            notify.notify_waiters();
            server.connect().await.expect("waiting failed to connect to named pipe.");
            server
        });

        while let Some(joinserver) = joinset.join_next().await {
            let server = match joinserver {
                Ok(s) => {
                    joinset.spawn(async move {
                        let server = makeserver(false);
                        server.connect().await.expect("server failed to connect to named pipe");
                        server
                    });
                    s
                },
                Err(e) => {
                    log::error!("Failed to accept named pipe connection: {}", e);
                    joinset.spawn(async move {
                        let server = makeserver(false);
                        server.connect().await.expect("server failed to connect to named pipe");
                        server
                    });
                    continue;
                }
            };

            let mut pid: u32 = 0;
            unsafe {
                win::System::Pipes::GetNamedPipeClientProcessId(server.as_raw_handle() as _, &mut pid as *mut u32);
            }
            log::debug!("Syscall named pipe client connected with pid: {}", pid);
            
            let (mut reader, mut writer) = tokio::io::split(server);

            //return the syscall response to caller in func.rs
            let closed = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let closed_ = closed.clone();

            let (tx, mut rx) = tokio::sync::mpsc::channel(1024);
            {
                let grpc_to_namedpipe_tx =  std::sync::Arc::new(tx);
                PID_MAP_GRPC_TO_NAMEDPIPE_CHANNEL.write().unwrap().insert(pid, grpc_to_namedpipe_tx.clone());
            }
            
            rt_.spawn(async move {
                while !closed.load(std::sync::atomic::Ordering::Relaxed) {
                    match rx.recv().await {
                        Some(response) => {
                            let response = format_mirror_syscall(&response);
                            match writer.write_all(response.as_bytes()).await {
                                Ok(_) => {
                                },
                                Err(err) => {
                                    log::error!("Failed to write mirror syscall response to named pipe for pid {}: err={}", pid, err);
                                    break;
                                }
                            }
                        },
                        None => {
                            break;
                        }
                    }
                }
                writer.shutdown().await.unwrap();
            });

            let _ = rt_.spawn(async move {
                loop {
                    //read command form namedpipe and send it to grpc.
                    let mut data = vec![0; 1024];
                    match reader.read(&mut data).await {
                        Ok(size) => {
                            if size > 0 as usize {
                                let message = String::from_utf8_lossy(&data[..size]);
                                if let Ok(mirror_cmd) = crate::serde_json::from_str::<MirrorSysCall>(&message)
                                    .map_err(|e| {
                                        log::error!("Failed to parse mirror syscall JSON: {}, data='{}'", e, message);
                                    }) {

                                    if let Some(sender) = crate::communicate::unpackager::NAMEDPIPE_TO_GRPC_CHANNEL.namedpipe_to_grpc_tx.as_ref() {
                                        sender.try_send(mirror_cmd.clone()).inspect(|_|{
                                        }).unwrap_or_else(|e| {
                                            log::warn!("Failed to forward mirror syscall to grpc channel: {} {:?}", e, mirror_cmd);
                                        });
                                    }
                                }
                            }
                            else {
                                break;
                            }
                        },
                        Err(e) => {
                            if e.kind() == std::io::ErrorKind::UnexpectedEof
                                || e.kind() == std::io::ErrorKind::BrokenPipe
                                || e.kind() == std::io::ErrorKind::ConnectionReset {
                                log::debug!("Syscall named pipe client pid {} disconnected", pid);
                            } else {
                                log::error!("Failed to read from syscall named pipe for pid {}: {}", pid, e);
                            }
                            break;
                        }
                    }
                }
                closed_.store(true, std::sync::atomic::Ordering::Relaxed);
                PID_MAP_GRPC_TO_NAMEDPIPE_CHANNEL.write().unwrap().remove(&pid);
            });
            
            _counter += 1;
        }
    });
}

pub fn format_mirror_syscall(call: &MirrorSysCall) -> String {
    let response = format!("{{\"cid\": {}, \"api\": \"{}\", \"args\": {{{}}}}}",
        call.cid,
        call.api,
        call.args.iter()
            .map(|(k, v)| format!("\"{}\": \"{}\"", k, v))
            .collect::<Vec<_>>()
            .join(", "));
    return response;
}

pub fn compiler_redirect_syscall_2() {
    use std::os::windows::ffi::OsStrExt;
    let os_string = std::ffi::OsString::from(r"\\.\pipe\os_operate_request_pipe");

    let mut name_wchars = os_string.encode_wide().collect::<Vec<_>>();
    name_wchars.push(0);

    let mut count  = 0;
    let rt = {crate::common::COCREW_RUNTIME.lock().unwrap().handle().clone()};
    let rt_ = rt.clone();
    rt_.spawn_blocking(move || { unsafe {

        let mut pipe = win::System::Pipes::CreateNamedPipeW(name_wchars.as_ptr(), 
        win::Storage::FileSystem::PIPE_ACCESS_DUPLEX, 
        win::System::Pipes::PIPE_TYPE_MESSAGE | win::System::Pipes::PIPE_READMODE_MESSAGE | win::System::Pipes::PIPE_WAIT,
        win::System::Pipes::PIPE_UNLIMITED_INSTANCES,
        65536,
        65536,
        0,
        std::ptr::null_mut());

        loop {
        
        if !pipe.is_null() && pipe != win::Foundation::INVALID_HANDLE_VALUE {
            let connected = win::System::Pipes::ConnectNamedPipe(pipe, std::ptr::null_mut());
            let connect_error = if connected == win::Foundation::FALSE {
                win::Foundation::GetLastError()
            }
            else {
                win::Foundation::ERROR_SUCCESS
            };

            if connected == win::Foundation::TRUE || connect_error == win::Foundation::ERROR_PIPE_CONNECTED {

                let handle = tools::ptr::HandleBox::new(pipe);
                let handle_ = handle.clone();

                pipe = win::System::Pipes::CreateNamedPipeW(name_wchars.as_ptr(),
                win::Storage::FileSystem::PIPE_ACCESS_DUPLEX, 
                win::System::Pipes::PIPE_TYPE_MESSAGE | win::System::Pipes::PIPE_READMODE_MESSAGE | win::System::Pipes::PIPE_WAIT,
                win::System::Pipes::PIPE_UNLIMITED_INSTANCES,
                65536,
                65536,
                0,
                std::ptr::null_mut());

                let mut pid: u32 = 0;
                win::System::Pipes::GetNamedPipeClientProcessId(handle.get().to_owned() as _, &mut pid as *mut u32);
                log::debug!("Named pipe client connected (count: {}, pid: {})", count, pid);

                let _ = rt.spawn_blocking(move || {

                    let mut buffer = vec![0u8; 512];
                    let mut bytes: u32 = 0;
                    loop {
                        let mut total_bytes_avail: u32 = 0;
                        let result = win::System::Pipes::PeekNamedPipe(
                            handle.get().to_owned() as _,
                            std::ptr::null_mut(),
                            0,
                            std::ptr::null_mut(),
                            &mut total_bytes_avail,
                            std::ptr::null_mut(),
                        );

                        if result == win::Foundation::FALSE {
                            let error = win::Foundation::GetLastError();
                            log::warn!("Peek pipe failed, error code: {}, message: {}, count: {} client pid: {}", error, tools::utils::get_winapi_error_message(error), count, pid);
                            break;
                        }
                        else if total_bytes_avail == 0 {
                            std::thread::sleep(std::time::Duration::from_millis(100));
                            continue;
                        }

                        let result = win::Storage::FileSystem::ReadFile(
                            handle.get().to_owned() as _,
                            buffer.as_mut_ptr() as *mut _,
                            512,
                            &mut bytes,
                            std::ptr::null_mut()
                        );
        
                        if result == win::Foundation::FALSE {
                            let error = win::Foundation::GetLastError();
                            log::warn!("Read pipe failed, error code: {}, message: {}, count: {}", error, tools::utils::get_winapi_error_message(error), count);
                            break;
                        }
                        else if bytes == 0 {
                            log::debug!("Client disconnected from pipe (0 bytes read, count: {})", count);
                            break;
                        }
                        else {
                            let message = String::from_utf8_lossy(&buffer[..bytes as usize]);

                            if let Ok(mirror_cmd) = crate::serde_json::from_str::<MirrorSysCall>(&message)
                                .map_err(|e| { log::error!("Failed to parse mirror syscall JSON: {}, data='{}'", e, message); }) 
                            {
                                if let Some(sender) = crate::communicate::unpackager::NAMEDPIPE_TO_GRPC_CHANNEL.namedpipe_to_grpc_tx.as_ref() {
                                    sender.try_send(mirror_cmd.clone()).inspect(|_|{
                                    }).unwrap_or_else(|e| {
                                        log::warn!("Failed to forward mirror syscall to grpc channel: {} {:?}", e, mirror_cmd);
                                    });
                                }
                            }
                        }
                    }
                    win::System::Pipes::DisconnectNamedPipe(handle.get().to_owned() as _);
                    win::Foundation::CloseHandle(handle.get().to_owned() as _);
                    log::debug!("Redirect syscall read named pipe task exited (count: {}, client pid: {})", count, pid);

                    PID_MAP_GRPC_TO_NAMEDPIPE_CHANNEL.write().unwrap().remove(&pid);
                });

                /* 
                let process = win::System::Threading::GetCurrentProcess();
                let dup_pipe: *mut core::ffi::c_void = std::ptr::null_mut();
                let ret = win::Foundation::DuplicateHandle(
                    process,
                    pipe,
                    process,
                    &dup_pipe as *const _ as *mut _,
                    0,
                    win::Foundation::FALSE,
                    win::Foundation::DUPLICATE_SAME_ACCESS
                );
                */

                let _ = rt.spawn_blocking( move || {

                    let (tx, mut rx) = tokio::sync::mpsc::channel(1024);
                    {
                        let grpc_to_namedpipe_tx =  std::sync::Arc::new(tx);
                        PID_MAP_GRPC_TO_NAMEDPIPE_CHANNEL.write().unwrap().insert(pid, grpc_to_namedpipe_tx.clone());
                    }

                    loop {
                        if let Some(response) = rx.blocking_recv() {

                            let response = format_mirror_syscall(&response);

                            let mut bytes: u32 = 0;
                            let result = win::Storage::FileSystem::WriteFile(
                                handle_.get().to_owned() as _,
                                response.as_bytes().as_ptr() as *const u8,
                                response.len() as u32,
                                &mut bytes,
                                std::ptr::null_mut()
                            );
                            if result == win::Foundation::FALSE {
                                let error = win::Foundation::GetLastError();
                                log::error!("Failed to write mirror syscall response to pipe. {:?} err: {}, message: {}", response, error, tools::utils::get_winapi_error_message(error));
                            }
                            else {
                            }
                        }
                        else {
                            log::warn!("Mirror syscall response channel closed, dropped receiver for pid: {}", pid);
                            break;
                        }
                    }
                });
            }
            else {
                let error = win::Foundation::GetLastError();
                log::debug!("Connect named pipe failed, error code: {}, message: {} count: {}", error, tools::utils::get_winapi_error_message(error), count);
                win::Foundation::CloseHandle(pipe as _);
                break;
            }
        }
        else {
            let error = win::Foundation::GetLastError();
            log::error!("Create named pipe failed, error code: {}, message: {} count: {}", error, tools::utils::get_winapi_error_message(error), count);
            break;
        }
        count += 1;
    }}});

}

#[cfg(test)]
mod tests {

    use super::*;
    async fn connect() -> std::result::Result<tokio::net::windows::named_pipe::NamedPipeClient, std::io::Error> {
        const PIPE_NAME: &str = r"\\.\pipe\os_operate_request_pipe";
        let client = loop {
            match tokio::net::windows::named_pipe::ClientOptions::new()
            .pipe_mode(tokio::net::windows::named_pipe::PipeMode::Message)
            .open(PIPE_NAME) {
                Ok(client) => break client,
                Err(e) if e.raw_os_error() == Some(win::Foundation::ERROR_PIPE_BUSY as i32) => (),
                Err(e) => return Err(e),
            }

            tokio::time::sleep(tokio::time::Duration::from_millis(50)).await;
        };

        return Ok(client);
    }

    #[tokio::test]
    async fn compiler_redirect_syscall_test() {
        println!("test compiler_redirect_syscall");
        tools::logger::init_once_logger();

        let _namedpipe_tx = crate::communicate::unpackager::NAMEDPIPE_TO_GRPC_CHANNEL.namedpipe_to_grpc_tx.clone();
        let mut namedpipe_rx = crate::communicate::unpackager::NAMEDPIPE_TO_GRPC_CHANNEL.namedpipe_to_grpc_rx.lock().await;

        compiler_redirect_syscall();

        tokio::time::sleep(tokio::time::Duration::from_secs(1)).await;

        let client = connect().await.unwrap();
        let _c2 = connect().await.unwrap();
        let _c3 = connect().await.unwrap();
        let _c4 = connect().await.unwrap();
        let _c5 = connect().await.unwrap();
        let _c6 = connect().await.unwrap();

        redirectdll::syscallredirect::async_connect_syscall_namedpipe();
        redirectdll::syscallredirect::async_connect_syscall_namedpipe();
        redirectdll::syscallredirect::async_connect_syscall_namedpipe();
        redirectdll::syscallredirect::async_connect_syscall_namedpipe();
        redirectdll::syscallredirect::async_connect_syscall_namedpipe();
        redirectdll::syscallredirect::async_connect_syscall_namedpipe();

        let (mut reader, mut writer) = tokio::io::split(client);

        //write meessage to pipe client
        for i in 0..10 {
            let command = MirrorSysCall {
                cid: i,
                api: "test".to_string(),
                args: std::collections::HashMap::new(),
            };

            let message = format!("{{\"cid\": {}, \"api\": \"{}\", \"args\": {{{}}}}}",
                    command.cid,
                    command.api,
                    command.args.iter()
                        .map(|(k, v)| format!("\"{}\": \"{}\"", k, v))
                        .collect::<Vec<_>>()
                        .join(", "));

            writer.write_all(message.as_bytes()).await.unwrap();
        }
        writer.shutdown().await.unwrap();

        //read message from mspc
        if let Some(mut rx) = namedpipe_rx.take() {
            for _ in 0..10 {
                let message = rx.recv().await;
                let command = message.unwrap();
                println!("received command in test: {:?}", command);
                let _response = MirrorSysCall {
                    cid: command.cid,
                    api: "response".to_string(),
                    args: std::collections::HashMap::new(),
                };
            }
        }

        //read message from pipe client
        let mut data = vec![0; 1024];
        for _ in 0..10 {
            match reader.read(&mut data).await {
                Ok(size) if size > 0 => {
                    let message = String::from_utf8_lossy(&data[..size]);
                    println!("received message in test: {}", message);
                },
                Ok(_) => {
                    println!("no data received");
                },
                Err(e) => {
                    println!("failed to read from pipe: {}", e);
                }
            }
        }

        println!("test compiler_redirect_request done.");
    }

    #[test]
    fn test_parse_mirror_command() {
        let mut args = std::collections::HashMap::new();
        args.insert("key".to_string(), r#"\\?\D:\turbobuild\target\debug\Replica"#.to_string());

        let command = MirrorSysCall {
            cid: 0,
            api: "NtQueryDirectoryFile".to_string(),
            args: args,
        };

        let json = format!("{{\"cid\": {}, \"api\": \"{}\", \"args\": {{{}}}}}",
                    command.cid,
                    command.api,
                    command.args.iter()
                        .map(|(k, v)| format!("\"{}\": {:?}", k, v))
                        .collect::<Vec<_>>()
                        .join(", "));

        println!("command: {}", json);

        let result = crate::serde_json::from_str::<MirrorSysCall>(&json);
        assert!(result.is_ok());
    }
}

