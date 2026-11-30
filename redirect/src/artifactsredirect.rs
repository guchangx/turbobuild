use crate::log;

use tokio::{io::AsyncWriteExt, io::AsyncSeekExt, net::windows::named_pipe::{
    ClientOptions,
    NamedPipeClient,
}};

async fn connect() -> Option<NamedPipeClient>
{
    const PIPE_NAME:&str = r"\\.\pipe\compile_artifacts_sync";

    for i in 0..3 {
        match ClientOptions::new()
            .open(PIPE_NAME) {
            Ok(client) => {
                return Some(client);
            },
            Err(err) => {
                if err.raw_os_error() == Some(231) { //ERROR_PIPE_BUSY
                    unsafe {
                        let _ = windows_sys::Win32::System::Pipes::WaitNamedPipeW(PIPE_NAME.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>().as_ptr(), 300 * (i + 1));
                    }
                    continue;
                }
                else {
                    log!(debug, "redirect failed to connect artifacts named pipe: {:?}", err);
                    break;
                }
            }
        }
    }
    return None;
}

pub struct Artifacts {
    pub project: String,
    pub path:  std::sync::Arc<String>,
    pub offset: i64,
    pub length: u64,
    pub content: Vec<u8>,
    pub done: Option<tokio::sync::oneshot::Sender<()>>,
}

pub struct Channel {
    pub tx: tokio::sync::mpsc::Sender<Artifacts>,
    rx: std::sync::Mutex<Option<tokio::sync::mpsc::Receiver<Artifacts>>>,
}

pub static REDIRECT_ARTIFACTS_CHANNEL: std::sync::LazyLock<Channel> = std::sync::LazyLock::new(|| {
    let (tx, rx) = tokio::sync::mpsc::channel::<Artifacts>(4096);
    let channel = Channel { tx, rx: std::sync::Mutex::new(Some(rx)) };
    return channel;
});

pub fn send_artifact(artifact: Artifacts) -> Result<(), ()> {
    match REDIRECT_ARTIFACTS_CHANNEL.tx.try_send(artifact) {
        Ok(()) => Ok(()),
        Err(tokio::sync::mpsc::error::TrySendError::Full(artifact)) => {
            log!(warn, "artifact queue is full; waiting for pipe transfer capacity");
            REDIRECT_ARTIFACTS_CHANNEL
                .tx
                .blocking_send(artifact)
                .map_err(|error| {
                    log!(error, "artifact queue closed while waiting for capacity: {:?}", error);
                })
        }
        Err(tokio::sync::mpsc::error::TrySendError::Closed(artifact)) => {
            log!(error, "artifact queue is closed; dropping artifact for {}", artifact.path);
            Err(())
        }
    }
}

fn redirect_artifacts_2_cocrew() {

    let mut rx =
        REDIRECT_ARTIFACTS_CHANNEL
        .rx
        .lock()
        .unwrap()
        .take().unwrap();

    let runtime = crate::REDIRECT_RUNTIME.handle().clone();
    let _ = runtime.spawn(async move {
        match connect().await {
            Some(mut client) => {
                log!(debug, "redirect success connect to artifacts named pipe");
                
                let mut chunks = std::collections::HashMap::<String, Artifacts>::new();
                
                let mut batch_recv_chunks: Vec<Artifacts> = Vec::with_capacity(64);
                loop {
                    batch_recv_chunks.clear();
                    let cnum = rx.recv_many(&mut batch_recv_chunks, 64).await;
                    
                    if cnum == 0 {
                        log!(debug, "loop receive artifacts end");
                        break;
                    }
                    else {
                        for mut artifacts in batch_recv_chunks.drain(..) {
                            
                            if let Some(chunk) = chunks.get_mut(artifacts.path.as_ref()) {
                                if artifacts.length == 0 { // last chunk, send all
                                    //offset + length + content + plen + path + projlen + project + continue
                                    let tsize = 8 + 8 + chunk.length as usize + 8 + chunk.path.len() + 8 + chunk.project.len() + 8;
                                    let mut buffer = Vec::with_capacity(8 + tsize);
    
                                    // write the length of the buffer first 8 bit
                                    buffer.extend_from_slice(&tsize.to_le_bytes());
    
                                    buffer.extend_from_slice(&(chunk.offset as i64).to_le_bytes());
                                    buffer.extend_from_slice(&(chunk.length as u64).to_le_bytes());
                                    buffer.extend_from_slice(chunk.content.as_slice());
                                    buffer.extend_from_slice(&(chunk.path.len() as u64).to_le_bytes());
                                    buffer.extend_from_slice(chunk.path.as_bytes());
                                    buffer.extend_from_slice(&(chunk.project.len() as u64).to_le_bytes());
                                    buffer.extend_from_slice(chunk.project.as_bytes());
                                    buffer.extend_from_slice(&0u64.to_le_bytes());
                                    
                                    if let Err(err) = client.write_all(&buffer).await {
                                        log!(debug, "redirect failed to write artifacts to named pipe: {:?}", err);
                                        break;
                                    }
                                    
                                    //client.flush().await.unwrap();
                                    if let Some(done) = artifacts.done {
                                        let _ = done.send(());
                                        log!(trace, "redirect_artifacts_2_cocrew done path: {}", artifacts.path);
                                    }
                                    chunks.remove(artifacts.path.as_ref());
                                    continue;
                                }
                                else if chunk.offset + chunk.length as i64 == artifacts.offset {
                                    //reserve
                                    chunk.length += artifacts.length;
                                    chunk.content.reserve(artifacts.length as usize);
                                    chunk.content.extend_from_slice(&artifacts.content);

                                    if chunk.length > 1048576 /* 1024 * 1024 */ {
                                        //offset + clength + content + plen + path + projlen + project + continue
                                        let tsize = 8 + 8 + chunk.length as usize + 8 + chunk.path.len() + 8 + chunk.project.len() + 8;
                                        let mut buffer = Vec::with_capacity(8 + tsize);
    
                                        // write the length of the buffer first 8 bit
                                        buffer.extend_from_slice(&tsize.to_le_bytes());
    
                                        buffer.extend_from_slice(&(chunk.offset as i64).to_le_bytes());
                                        buffer.extend_from_slice(&(chunk.length as u64).to_le_bytes());
                                        buffer.extend_from_slice(chunk.content.as_slice());
                                        buffer.extend_from_slice(&(chunk.path.len() as u64).to_le_bytes());
                                        buffer.extend_from_slice(chunk.path.as_bytes());
                                        buffer.extend_from_slice(&(chunk.project.len() as u64).to_le_bytes());
                                        buffer.extend_from_slice(chunk.project.as_bytes());
                                        buffer.extend_from_slice(&1u64.to_le_bytes());
                                    
                                        if let Err(err) = client.write_all(&buffer).await {
                                            log!(debug, "redirect failed to write artifacts to named pipe: {:?}", err);
                                            break;
                                        }

                                        chunk.offset = chunk.offset + chunk.length as i64;
                                        chunk.length = 0;
                                        chunk.content.clear();
                                    }
                                    continue;
                                }
                                else {
                                    
                                    //insert
                                    if artifacts.offset == 0 {
                                        if artifacts.length == chunk.offset as u64 {
                                            artifacts.content.append(&mut chunk.content);
                                            chunk.content = artifacts.content;
    
                                            chunk.offset = artifacts.offset;
                                            chunk.length += artifacts.length;
                                            continue;
                                        }
                                    }
    
                                    //offset + clength + content + plen + path + projlen + project + continue
                                    let tsize = 8 + 8 + chunk.length as usize + 8 + chunk.path.len() + 8 + chunk.project.len() + 8;
                                    let mut buffer = Vec::with_capacity(8 + tsize);
    
                                    // write the total length of the buffer first 8 bit
                                    buffer.extend_from_slice(&tsize.to_le_bytes());
    
                                    buffer.extend_from_slice(&(chunk.offset as i64).to_le_bytes());
                                    buffer.extend_from_slice(&(chunk.length as u64).to_le_bytes());
                                    buffer.extend_from_slice(chunk.content.as_slice());
                                    buffer.extend_from_slice(&(chunk.path.len() as u64).to_le_bytes());
                                    buffer.extend_from_slice(chunk.path.as_bytes());
                                    buffer.extend_from_slice(&(chunk.project.len() as u64).to_le_bytes());
                                    buffer.extend_from_slice(chunk.project.as_bytes());
                                    buffer.extend_from_slice(&1u64.to_le_bytes());
    
                                    if let Err(err) = client.write_all(&buffer).await {
                                        log!(debug, "redirect failed to write artifacts to named pipe: {:?}", err);
                                        break;
                                    }
                                     
                                    //repalace
                                    chunk.offset = artifacts.offset;
                                    chunk.length = artifacts.length;
                                    chunk.content = artifacts.content;
                                    continue;
                                }
                            }
                            else {
                                if 0 == artifacts.offset && artifacts.done.is_some() {

                                    //offset + contentlength + content + pathlen + path + projlen + project + continue
                                    let tsize = 8 + 8 + artifacts.content.len() as usize + 8 + artifacts.path.len() + 8 + artifacts.project.len() + 8;
                                    let mut buffer = Vec::with_capacity(8 + tsize);
    
                                    // write the length of the buffer first 8 bit
                                    buffer.extend_from_slice(&tsize.to_le_bytes());
    
                                    buffer.extend_from_slice(&(artifacts.offset as i64).to_le_bytes());
                                    buffer.extend_from_slice(&(artifacts.length as u64).to_le_bytes());
                                    buffer.extend_from_slice(artifacts.content.as_slice());
                                    buffer.extend_from_slice(&(artifacts.path.len() as u64).to_le_bytes());
                                    buffer.extend_from_slice(artifacts.path.as_bytes());
                                    buffer.extend_from_slice(&(artifacts.project.len() as u64).to_le_bytes());
                                    buffer.extend_from_slice(artifacts.project.as_bytes());
                                    buffer.extend_from_slice(&0u64.to_le_bytes());
                                    
                                    if let Err(err) = client.write_all(&buffer).await {
                                        log!(debug, "redirect failed to write artifacts to named pipe: {:?}", err);
                                        break;
                                    }

                                    //client.flush().await.unwrap();
                                    let _ = artifacts.done.take().unwrap().send(());
                                    log!(trace, "redirect_artifacts_2_cocrew done path: {} offset: {} length: {}", artifacts.path, artifacts.offset, artifacts.length);
                                }
                                else { 
                                    chunks.insert(artifacts.path.as_ref().to_string(), artifacts);
                                }
                                continue;
                            }
                        }
                    }
                }
            }
            None => {
                log!(debug, "redirect failed to connect artifacts redirect named pipe");
            }
        }
    });
}

pub fn async_connect_artifacts_namedpipe() {
    redirect_artifacts_2_cocrew();
    //persist_artifact_to_local();
}

pub fn persist_artifact_to_local() {

    let mut rx =
        REDIRECT_ARTIFACTS_CHANNEL
        .rx
        .lock()
        .unwrap()
        .take().unwrap();

    let runtime = crate::REDIRECT_RUNTIME.handle().clone();

    let _ = runtime.spawn(async move {
        let mut openfiles = std::collections::HashMap::<String, tokio::fs::File>::new();

        while let Some(artifacts) = rx.recv().await {
            
            if !openfiles.contains_key(artifacts.path.as_ref()) {
                let file = match tokio::fs::OpenOptions::new()
                    .write(true)
                    .create(true)
                    .truncate(true)
                    .open(&artifacts.path.replace("obj", "art"))
                    .await
                {
                    Ok(file) => file,
                    Err(err) => {
                        log!(debug, "failed to open artifact file: {:?}, error: {:?}", artifacts.path, err);
                        continue;
                    }
                };

                log!(debug, "open artifact file: {:?}", artifacts.path);
                openfiles.insert(artifacts.path.as_ref().to_string(), file);
            }

            log!(debug, "write artifact file: {:?}, offset: {:?}, size: {:?}, content length: {:?}", artifacts.path, artifacts.offset, artifacts.length, &artifacts.content.len());

            if artifacts.length > 0 {
                let file = openfiles.get_mut(artifacts.path.as_ref()).unwrap();
                file.seek(tokio::io::SeekFrom::Start(artifacts.offset as u64)).await.unwrap();
    
                if let Err(err) = file.write_all(&artifacts.content).await {
                    log!(debug, "failed to write artifacts to local file: {:?}, error: {:?}", artifacts.path, err);
                }
            } 
            else {
                let mut file = openfiles.remove(artifacts.path.as_ref()).unwrap();
                if let Err(err) = file.flush().await {
                    log!(debug, "failed to flush artifacts to local file: {:?}, error: {:?}", artifacts.path, err);
                }
            }
        };
    });
}