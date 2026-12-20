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
    } else {
        p.game_name
            .as_deref()
            .filter(|s| !s.is_empty())
            .map(GameKey::NonSteam)
    }
}

/// A friend just started a game (or switched games).
#[derive(Debug, PartialEq)]
pub enum FriendGame {
    /// The game's name is known: notify now.
    Known { title: String, body: String },
    /// A game outside the library: its name arrives later, in `Event::AppNames`.
    Unknown {
        steam_id: model::SteamId,
        title: String,
        app_id: model::AppId,
    },
}

/// Returns what a friend transitioned into. Skips the initial persona snapshot
/// before the friend is in `state.personas`.
pub fn friend_started_playing(state: &client::State, next: &model::Persona) -> Option<FriendGame> {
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
        .filter(|s| !s.is_empty());
    match (game, next.game_app_id) {
        (Some(game), _) => Some(FriendGame::Known {
            title,
            body: i18n::t!("Playing {game}", game = game),
        }),
        (None, Some(app_id)) => Some(FriendGame::Unknown {
            steam_id: next.steam_id,
            title,
            app_id,
        }),
        (None, None) => None,
    }
}

/// How long a notice waits for the name of a game outside the library.
const NAME_WAIT: f64 = 30.0;

/// Notices for friends whose game is outside the library, waiting for its name.
/// A game Steam has no public info for is never named, so it never notifies.
#[derive(Default)]
pub struct Waiting(Vec<(model::SteamId, String, model::AppId, f64)>);

impl Waiting {
    pub fn add(&mut self, steam_id: model::SteamId, title: String, app_id: model::AppId, now: f64) {
        self.0.push((steam_id, title, app_id, now + NAME_WAIT));
    }

    /// The notices whose game is named by now, as `(title, body)`. Drops the
    /// ones that timed out, and the ones whose friend already left the game.
    pub fn take_ready(&mut self, state: &client::State, now: f64) -> Vec<(String, String)> {
        let mut ready = Vec::new();
        self.0.retain(|(steam_id, title, app_id, until)| {
            if now >= *until
                || state.personas.get(steam_id).and_then(|p| p.game_app_id) != Some(*app_id)
            {
                return false;
            }
            match state.app_name(*app_id) {
                Some(game) => {
                    ready.push((title.clone(), i18n::t!("Playing {game}", game = game)));
                    false
                }
                None => true,
            }
        });
        ready
    }
}

#[cfg(any(target_os = "linux", test))]
fn escape_markup(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
    out
}

#[cfg(target_os = "linux")]
pub fn send(rt: &tokio::runtime::Runtime, title: String, body: String) {
    use std::collections::HashMap;
    use std::sync::OnceLock;
    use tokio::sync::Mutex;

    static CONN: OnceLock<Mutex<Option<zbus::Connection>>> = OnceLock::new();

    rt.spawn(async move {
        let slot = CONN.get_or_init(|| Mutex::new(None));
        let conn = {
            let mut guard = slot.lock().await;
            if let Some(c) = guard.as_ref() {
                c.clone()
            } else {
                match zbus::Connection::session().await {
                    Ok(c) => {
                        *guard = Some(c.clone());
                        c
                    }
                    Err(e) => {
                        tracing::debug!("Desktop notification session bus unavailable: {e}");
                        return;
                    }
                }
            }
        };
        let escaped_body = escape_markup(&body);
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
                    escaped_body.as_str(),
                    Vec::<&str>::new(),
                    hints,
                    5000i32,
                ),
            )
            .await
        {
            tracing::debug!("Desktop notification failed: {e}");
            // Drop the cached connection so a session bus restart can reconnect.
            *slot.lock().await = None;
        }
    });
}

#[cfg(not(target_os = "linux"))]
pub fn send(_rt: &tokio::runtime::Runtime, _title: String, _body: String) {
    // shortcut: Windows/macOS desktop notifications not wired yet; add WinRT/UNUserNotificationCenter when needed.
}

#[cfg(test)]
mod tests {
    use super::{FriendGame, Waiting, friend_started_playing};
    use model::{OwnedApp, Persona, PersonaState, Relationship};

    fn known(notice: Option<FriendGame>) -> (String, String) {
        match notice {
            Some(FriendGame::Known { title, body }) => (title, body),
            other => panic!("expected a named game, got {other:?}"),
        }
    }

    fn state_with_friend(friend_id: u64) -> client::State {
        client::State {
            steam_id: 1,
            friends: [(friend_id, Relationship::Friend)].into_iter().collect(),
            apps: Some(
                [(
                    730,
                    OwnedApp {
                        app_id: 730,
                        name: "Counter-Strike 2".into(),
                        ..Default::default()
                    },
                )]
                .into_iter()
                .collect(),
            ),
            ..client::State::default()
        }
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
            Persona {
                steam_id: 42,
                name: "Alice".into(),
                state: PersonaState::Online,
                ..Default::default()
            },
        );

        let playing = Persona {
            steam_id: 42,
            name: "Alice".into(),
            state: PersonaState::Online,
            game_app_id: Some(730),
            ..Default::default()
        };
        let notice = friend_started_playing(&state, &playing).expect("expected notification");
        let (title, body) = known(Some(notice));
        assert_eq!(title, "Alice");
        assert!(body.contains("Counter-Strike 2"), "got {body}");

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
        let switched_notice =
            friend_started_playing(&state, &switched).expect("expected switch notification");
        let (_, body) = known(Some(switched_notice));
        assert!(body.contains("Dota 2"), "got {body}");
    }

    #[test]
    fn triggers_for_non_steam_game() {
        let mut state = state_with_friend(42);
        state.personas.insert(
            42,
            Persona {
                steam_id: 42,
                name: "Alice".into(),
                state: PersonaState::Online,
                ..Default::default()
            },
        );

        let playing = Persona {
            steam_id: 42,
            name: "Alice".into(),
            state: PersonaState::Online,
            game_name: Some("Celeste".into()),
            ..Default::default()
        };
        let notice =
            friend_started_playing(&state, &playing).expect("expected non-Steam notification");
        let (_, body) = known(Some(notice));
        assert!(body.contains("Celeste"), "got {body}");

        state.personas.insert(42, playing.clone());
        assert_eq!(friend_started_playing(&state, &playing), None);
    }

    #[test]
    fn waits_for_the_name_of_a_game_outside_the_library() {
        let mut state = state_with_friend(42);
        state.personas.insert(
            42,
            Persona {
                steam_id: 42,
                name: "Alice".into(),
                state: PersonaState::Online,
                ..Default::default()
            },
        );

        let playing = Persona {
            steam_id: 42,
            name: "Alice".into(),
            state: PersonaState::Online,
            game_app_id: Some(570),
            ..Default::default()
        };
        let Some(FriendGame::Unknown {
            steam_id,
            title,
            app_id,
        }) = friend_started_playing(&state, &playing)
        else {
            panic!("expected a game whose name is unknown");
        };
        assert_eq!((steam_id, title.as_str(), app_id), (42, "Alice", 570));

        state.apply(&client::Event::Personas(vec![playing]));
        let mut waiting = Waiting::default();
        waiting.add(steam_id, title, app_id, 0.0);
        assert!(waiting.take_ready(&state, 1.0).is_empty());

        state.apply(&client::Event::AppNames(vec![(570, "Dota 2".into())]));
        let ready = waiting.take_ready(&state, 1.0);
        assert_eq!(ready.len(), 1);
        assert!(ready[0].1.contains("Dota 2"), "got {}", ready[0].1);
    }

    #[test]
    fn drops_a_notice_whose_name_never_arrives() {
        let mut state = state_with_friend(42);
        state.personas.insert(
            42,
            Persona {
                steam_id: 42,
                name: "Alice".into(),
                state: PersonaState::Online,
                game_app_id: Some(570),
                ..Default::default()
            },
        );

        let mut waiting = Waiting::default();
        waiting.add(42, "Alice".into(), 570, 0.0);
        assert!(
            waiting.take_ready(&state, 1.0).is_empty(),
            "still unnamed, still playing"
        );
        assert!(waiting.take_ready(&state, 31.0).is_empty(), "timed out");

        waiting.add(42, "Alice".into(), 570, 0.0);
        state.personas.get_mut(&42).expect("friend").game_app_id = None;
        assert!(waiting.take_ready(&state, 1.0).is_empty(), "left the game");
    }

    #[test]
    fn ignores_self_and_non_friends() {
        let mut state = state_with_friend(42);
        state.personas.insert(
            1,
            Persona {
                steam_id: 1,
                name: "Me".into(),
                ..Default::default()
            },
        );
        state.personas.insert(
            99,
            Persona {
                steam_id: 99,
                name: "Stranger".into(),
                ..Default::default()
            },
        );

        let self_playing = Persona {
            steam_id: 1,
            name: "Me".into(),
            game_app_id: Some(730),
            ..Default::default()
        };
        let stranger_playing = Persona {
            steam_id: 99,
            name: "Stranger".into(),
            game_app_id: Some(730),
            ..Default::default()
        };

        assert_eq!(friend_started_playing(&state, &self_playing), None);
        assert_eq!(friend_started_playing(&state, &stranger_playing), None);
    }

    #[test]
    fn escapes_markup_special_chars() {
        assert_eq!(
            super::escape_markup("Mount & Blade <script>1 > 0</script>"),
            "Mount &amp; Blade &lt;script&gt;1 &gt; 0&lt;/script&gt;"
        );
    }
}
