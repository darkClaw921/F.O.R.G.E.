use super::{models::Source, NativePush, Notification};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::Duration,
};

pub async fn watch_attention(
    state: Arc<NativePush>,
    attention: Arc<crate::attention::AttentionState>,
) {
    let mut previous: Option<HashMap<String, bool>> = None;
    let mut idle: HashSet<String> = HashSet::new();
    let mut tick = tokio::time::interval(Duration::from_millis(1500));
    loop {
        tick.tick().await;
        let current = attention.snapshot().await;
        // idle_snapshot is journal-confirmed completion, not silence/disappearing output.
        let current_idle: HashSet<_> = attention.idle_snapshot().await.into_keys().collect();
        if let Some(previous) = &previous {
            let sessions = crate::tmux::list_sessions().await.unwrap_or_default();
            for (name, kind) in current
                .iter()
                .filter(|(name, value)| **value && !previous.get(*name).copied().unwrap_or(false))
                .map(|(name, _)| (name, Source::Attention))
                .chain(
                    current_idle
                        .difference(&idle)
                        .map(|name| (name, Source::Complete)),
                )
            {
                let Some(session) = sessions.iter().find(|s| s.name == *name) else {
                    continue;
                };
                let mut event = Notification::new(
                    kind,
                    &format!("session:{}:{}:{}", session.id, name, uuid::Uuid::new_v4()),
                );
                event.session_id = Some(session.id.clone());
                event.session_name = Some(name.clone());
                let _ = state.emit(event).await;
            }
        }
        previous = Some(current);
        idle = current_idle;
    }
}
pub async fn watch_echo(state: Arc<NativePush>, echo: Arc<forge_echo::EchoState>) {
    let mut receiver = echo.broadcast.subscribe();
    loop {
        match receiver.recv().await {
            Ok(event) => {
                if let (
                    forge_echo::ws::protocol::ServerMsg::AssistantDone {
                        run_id, message_id, ..
                    },
                    Some(conversation),
                ) = (event.msg, event.conversation_id)
                {
                    let mut n = Notification::new(
                        Source::Complete,
                        &format!("echo:{conversation}:{run_id}:{message_id}"),
                    );
                    n.provider = Some("echo".into());
                    n.conversation_id = Some(conversation);
                    n.message_id = Some(message_id);
                    let _ = state.emit(n).await;
                }
            }
            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
            Err(_) => break,
        }
    }
}
pub async fn watch_telegram(state: Arc<NativePush>, telegram: Arc<forge_telegram::TelegramState>) {
    let mut receiver = telegram.subscribe();
    let mut account = telegram
        .login_state_dto()
        .await
        .user
        .map(|u| u.id.to_string());
    // Skip startup backlog and keep ordered account transitions; never relabel an old event after relogin.
    drain_account(&mut receiver, &mut account, |event| match event {
        forge_telegram::TgServerMsg::LoginState(login) => {
            Some(login.user.map(|u| u.id.to_string()))
        }
        _ => None,
    });
    loop {
        match receiver.recv().await {
            Ok(forge_telegram::TgServerMsg::NewMessage {
                message,
                muted: false,
                archived: false,
            }) if !message.out => {
                let Some(account) = account.clone() else {
                    continue;
                };
                let mut n = Notification::new(
                    Source::Messenger,
                    &format!("telegram:{account}:{}:{}", message.dialog_id, message.id),
                );
                n.provider = Some("telegram".into());
                n.account_id = Some(account);
                n.chat_id = Some(message.dialog_id);
                n.message_id = Some(message.id.to_string());
                let _ = state.emit(n).await;
            }
            Ok(forge_telegram::TgServerMsg::LoginState(login)) => {
                account = login.user.map(|u| u.id.to_string());
            }
            Ok(_) => {}
            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                account = telegram
                    .login_state_dto()
                    .await
                    .user
                    .map(|u| u.id.to_string());
                drain_account(&mut receiver, &mut account, |event| match event {
                    forge_telegram::TgServerMsg::LoginState(login) => {
                        Some(login.user.map(|u| u.id.to_string()))
                    }
                    _ => None,
                });
            }
            Err(_) => break,
        }
    }
}
pub async fn watch_vk(state: Arc<NativePush>, vk: Arc<forge_vk::VkState>) {
    let mut receiver = vk.subscribe();
    let mut account = vk.login_state_dto().await.user.map(|u| u.id.to_string());
    // Skip startup backlog and keep ordered account transitions; never relabel an old event after relogin.
    drain_account(&mut receiver, &mut account, |event| match event {
        forge_vk::VkServerMsg::LoginState(login) => Some(login.user.map(|u| u.id.to_string())),
        _ => None,
    });
    loop {
        match receiver.recv().await {
            Ok(forge_vk::VkServerMsg::NewMessage {
                message,
                muted: false,
                archived: false,
            }) if !message.out => {
                let Some(account) = account.clone() else {
                    continue;
                };
                let mut n = Notification::new(
                    Source::Messenger,
                    &format!("vk:{account}:{}:{}", message.dialog_id, message.id),
                );
                n.provider = Some("vk".into());
                n.account_id = Some(account);
                n.chat_id = Some(message.dialog_id);
                n.message_id = Some(message.id.to_string());
                let _ = state.emit(n).await;
            }
            Ok(forge_vk::VkServerMsg::LoginState(login)) => {
                account = login.user.map(|u| u.id.to_string());
            }
            Ok(_) => {}
            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                account = vk.login_state_dto().await.user.map(|u| u.id.to_string());
                drain_account(&mut receiver, &mut account, |event| match event {
                    forge_vk::VkServerMsg::LoginState(login) => {
                        Some(login.user.map(|u| u.id.to_string()))
                    }
                    _ => None,
                });
            }
            Err(_) => break,
        }
    }
}
pub async fn watch_bitrix(state: Arc<NativePush>, registry: Arc<forge_bitrix::B24Registry>) {
    let mut composition = registry.subscribe_composition();
    let mut started = HashSet::new();
    loop {
        for portal in registry.list() {
            let id = portal.portal_id();
            if id.is_empty() || !started.insert(id.clone()) {
                continue;
            }
            let state = state.clone();
            tokio::spawn(async move {
                let mut receiver = portal.subscribe();
                let mut account = portal
                    .login_state_dto()
                    .await
                    .user
                    .map(|u| u.id.to_string());
                drain_account(&mut receiver, &mut account, |event| match event {
                    forge_bitrix::B24ServerMsg::LoginState(login) => {
                        Some(login.user.map(|u| u.id.to_string()))
                    }
                    _ => None,
                });
                loop {
                    tokio::select! {
                        _=portal.shutdown.cancelled()=>break,
                        event=receiver.recv()=>match event{
                            Ok(forge_bitrix::B24ServerMsg::MessageNew{message,dialog_id,muted:false})if!message.out=>{
                                let Some(account)=account.clone() else{continue;};
                                let mut n=Notification::new(Source::Messenger,&format!("bitrix:{id}:{}:{dialog_id}:{}",account,message.id));
                                n.provider=Some("bitrix".into());n.account_id=Some(account);n.portal_id=Some(id.clone());n.chat_id=Some(dialog_id);n.message_id=Some(message.id.to_string());let _=state.emit(n).await;
                            },Ok(forge_bitrix::B24ServerMsg::LoginState(login))=>{account=login.user.map(|u|u.id.to_string());},Ok(_)=>{},Err(tokio::sync::broadcast::error::RecvError::Lagged(_))=>{
                            account=portal.login_state_dto().await.user.map(|u|u.id.to_string());
                            drain_account(&mut receiver, &mut account, |event| match event { forge_bitrix::B24ServerMsg::LoginState(login) => Some(login.user.map(|u|u.id.to_string())), _ => None });
                        },Err(_)=>break,
                        }
                    }
                }
            });
        }
        let current: HashSet<_> = registry.ids().into_iter().collect();
        started.retain(|id| current.contains(id));
        tokio::select! {_=registry.shutdown.cancelled()=>break,result=composition.changed()=>if result.is_err(){break;}}
    }
}

/// Drop incomplete backlog after an account snapshot, including repeated lag markers.
pub(super) fn drain_account<T: Clone>(
    receiver: &mut tokio::sync::broadcast::Receiver<T>,
    account: &mut Option<String>,
    mut identity: impl FnMut(T) -> Option<Option<String>>,
) {
    loop {
        match receiver.try_recv() {
            Ok(event) => {
                if let Some(next) = identity(event) {
                    *account = next;
                }
            }
            Err(tokio::sync::broadcast::error::TryRecvError::Lagged(_)) => continue,
            Err(_) => break,
        }
    }
}
