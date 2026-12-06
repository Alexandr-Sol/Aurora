//! OS desktop notifications (`org.freedesktop.Notifications` over D-Bus on Linux)
//! and friend-in-game transition detection.

#[derive(PartialEq, Eq)]
enum GameKey<'a> {
    App(model::AppId),
    NonSteam(&'a str),
}

fn game_key(p: &model::Persona) -> Option<GameKey<'_>> {
    if let Some(id) = p.game_app_id {
        Some(GameKey::App(id))
    } else if let Some(name) = p.game_name.as_deref().filter(|s| !s.is_empty()) {
        Some(GameKey::NonSteam(name))
    } else {
        None
    }
}

/// Returns `(title, body)` when a friend transitions into a game (or switches games).
/// Skips the initial persona snapshot before the friend is in `state.personas`.
pub fn friend_started_playing(state: &client::State, next: &model::Persona) -> Option<(String, String)> {
    if next.steam_id == state.steam_id {
        return None;
    }
    if state.friends.get(&next.steam_id) != Some(&model::Relationship::Friend) {
        return None;
    }
    let prev = state.personas.get(&next.steam_id)?;
    let new_key = game_key(next)?;
    if game_key(prev) == Some(new_key) {
        return None;
    }
    let title = next.display_name();
    let game = next
        .game_app_id
        .and_then(|id| state.app_name(id).map(String::from))
        .or_else(|| next.game_name.clone())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| i18n::t!("a game").to_string());
    let body = i18n::t!("Playing {game}", game = game);
    Some((title, body))
}

#[cfg(target_os = "linux")]
pub fn send(rt: &tokio::runtime::Runtime, title: String, body: String) {
    use std::collections::HashMap;
    use std::sync::OnceLock;
    use tokio::sync::OnceCell;

    static CONN: OnceLock<OnceCell<zbus::Connection>> = OnceLock::new();

    rt.spawn(async move {
        let cell = CONN.get_or_init(OnceCell::new);
        let conn = match cell.get_or_try_init(zbus::Connection::session).await {
            Ok(c) => c,
            Err(e) => {
                tracing::debug!("Desktop notification session bus unavailable: {e}");
                return;
            }
        };
        let mut hints: HashMap<&str, zbus::zvariant::Value<'_>> = HashMap::new();
        hints.insert("desktop-entry", zbus::zvariant::Value::from("aurora"));
        if let Err(e) = conn
            .call_method(
                Some("org.freedesktop.Notifications"),
                "/org/freedesktop/Notifications",
                Some("org.freedesktop.Notifications"),
                "Notify",
                &(
                    i18n::BRAND,
                    0u32,
                    "aurora",
                    title.as_str(),
                    body.as_str(),
                    Vec::<&str>::new(),
                    hints,
                    5000i32,
                ),
            )
            .await
        {
            tracing::debug!("Desktop notification failed: {e}");
        }
    });
}

#[cfg(not(target_os = "linux"))]
pub fn send(_rt: &tokio::runtime::Runtime, _title: String, _body: String) {
    // shortcut: Windows/macOS desktop notifications not wired yet; add WinRT/UNUserNotificationCenter when needed.
}

#[cfg(test)]
mod tests {
    use super::friend_started_playing;
    use model::{OwnedApp, Persona, PersonaState, Relationship};

    fn state_with_friend(friend_id: u64) -> client::State {
        let mut s = client::State::default();
        s.steam_id = 1;
        s.friends.insert(friend_id, Relationship::Friend);
        s.apps = Some(
            [(
                730,
                OwnedApp { app_id: 730, name: "Counter-Strike 2".into(), ..Default::default() },
            )]
            .into_iter()
            .collect(),
        );
        s
    }

    #[test]
    fn skips_initial_persona_snapshot() {
        let state = state_with_friend(42);
        let next = Persona {
            steam_id: 42,
            name: "Alice".into(),
            state: PersonaState::Online,
            game_app_id: Some(730),
            ..Default::default()
        };
        assert_eq!(friend_started_playing(&state, &next), None);
    }

    #[test]
    fn triggers_when_friend_starts_playing_and_deduplicates_same_app() {
        let mut state = state_with_friend(42);
        state.personas.insert(
            42,
            Persona { steam_id: 42, name: "Alice".into(), state: PersonaState::Online, ..Default::default() },
        );

        let playing = Persona {
            steam_id: 42,
            name: "Alice".into(),
            state: PersonaState::Online,
            game_app_id: Some(730),
            ..Default::default()
        };
        let notice = friend_started_playing(&state, &playing).expect("expected notification");
        assert_eq!(notice.0, "Alice");
        assert!(notice.1.contains("Counter-Strike 2"), "got {}", notice.1);

        state.personas.insert(42, playing.clone());
        let rich_update = Persona {
            game_name: Some("Counter-Strike 2".into()),
            rich_status: Some("Competitive".into()),
            ..playing
        };
        assert_eq!(friend_started_playing(&state, &rich_update), None);

        let switched = Persona {
            steam_id: 42,
            name: "Alice".into(),
            state: PersonaState::Online,
            game_app_id: Some(570),
            game_name: Some("Dota 2".into()),
            ..Default::default()
        };
        let switched_notice = friend_started_playing(&state, &switched).expect("expected switch notification");
        assert!(switched_notice.1.contains("Dota 2"), "got {}", switched_notice.1);
    }

    #[test]
    fn triggers_for_non_steam_game() {
        let mut state = state_with_friend(42);
        state.personas.insert(
            42,
            Persona { steam_id: 42, name: "Alice".into(), state: PersonaState::Online, ..Default::default() },
        );

        let playing = Persona {
            steam_id: 42,
            name: "Alice".into(),
            state: PersonaState::Online,
            game_name: Some("Celeste".into()),
            ..Default::default()
        };
        let notice = friend_started_playing(&state, &playing).expect("expected non-Steam notification");
        assert!(notice.1.contains("Celeste"), "got {}", notice.1);

        state.personas.insert(42, playing.clone());
        assert_eq!(friend_started_playing(&state, &playing), None);
    }

    #[test]
    fn ignores_self_and_non_friends() {
        let mut state = state_with_friend(42);
        state.personas.insert(1, Persona { steam_id: 1, name: "Me".into(), ..Default::default() });
        state.personas.insert(99, Persona { steam_id: 99, name: "Stranger".into(), ..Default::default() });

        let self_playing = Persona { steam_id: 1, name: "Me".into(), game_app_id: Some(730), ..Default::default() };
        let stranger_playing = Persona { steam_id: 99, name: "Stranger".into(), game_app_id: Some(730), ..Default::default() };

        assert_eq!(friend_started_playing(&state, &self_playing), None);
        assert_eq!(friend_started_playing(&state, &stranger_playing), None);
    }
}
