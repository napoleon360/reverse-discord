use crate::e2e_j58_hs_b_chess_review::{
    engine, raw_id, scratch_log, spawn_server, Account, JsonId, TestServer, PASSWORD,
};
use rcord_proto::ids::Snowflake;
use reqwest::header::AUTHORIZATION;
use reqwest::Client;
use reqwest::{Method, StatusCode};
use serde_json::{json, Value};

async fn session_of(server: &TestServer, result_id: Snowflake) -> Snowflake {
    let (session,): (i64,) = sqlx::query_as("SELECT session_id FROM activity_results WHERE id = ?")
        .bind(raw_id(result_id))
        .fetch_one(&server.state.db.pool)
        .await
        .expect("archived game");
    Snowflake::from_u64(u64::try_from(session).expect("session id"))
}

async fn exercises(server: &TestServer, account: &Account) -> Value {
    let (status, list) = server.get("/activities/chess/exercises", account).await;
    assert_eq!(status, StatusCode::OK, "{list}");
    list
}

fn plies_of(list: &Value) -> Vec<(Snowflake, u64)> {
    list["exercises"]
        .as_array()
        .expect("exercises")
        .iter()
        .map(|entry| {
            (
                entry["result_id"].snowflake().expect("result id"),
                entry["ply"].as_u64().expect("ply"),
            )
        })
        .collect()
}

#[tokio::test]
async fn the_end_screen_finds_its_game_the_card_reads_the_review_and_mistakes_become_exercises() {
    let log = scratch_log("review-ui");
    let server = spawn_server(Some(engine("fast", &log).await)).await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let dave = server.register("dave").await;
    let (_, channel_id) = server.guild_channel(&carol, &[&alice, &bob]).await;
    let mut alice_ws = server.connect(&alice).await;
    let mut bob_ws = server.connect(&bob).await;
    let result_id = server
        .scholars_mate(channel_id, (&alice, &mut alice_ws), (&bob, &mut bob_ws))
        .await;
    let session_id = session_of(&server, result_id).await;

    for (account, expected) in [
        (&alice, json!(result_id.to_string())),
        (&bob, json!(result_id.to_string())),
        (&carol, json!(result_id.to_string())),
        (&dave, Value::Null),
    ] {
        let (status, target) = server
            .get(&format!("/activities/{session_id}/result"), account)
            .await;
        assert_eq!(status, StatusCode::OK, "{target}");
        assert_eq!(target["result_id"], expected);
    }
    let (status, unknown) = server.get("/activities/987654321/result", &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(unknown, json!({ "result_id": null }));

    let card_path = format!("/activities/results/{result_id}/review/card");
    let (status, card) = server.get(&card_path, &carol).await;
    assert_eq!(status, StatusCode::OK, "{card}");
    assert_eq!(card["status"], Value::Null);
    assert_eq!(card["white"]["name"], "alice");
    assert_eq!(card["black"]["name"], "bob");
    assert_eq!(card["white"]["accuracy"], Value::Null);
    assert_eq!(card["total_plies"], 7);
    let (status, refused) = server.get(&card_path, &dave).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, missing) = server
        .get("/activities/results/987654321/review/card", &dave)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(
        refused, missing,
        "an outsider learns nothing about the game"
    );

    let (status, launched) = server.review(result_id, &alice, json!({})).await;
    assert_eq!(status, StatusCode::OK, "{launched}");
    let settled = alice_ws.review_settled(result_id).await;
    assert_eq!(settled["status"], "ready", "{settled}");

    let (status, card) = server.get(&card_path, &carol).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(card["status"], "ready");
    assert!(card["white"]["accuracy"].is_number(), "{card}");
    assert!(card["black"]["accuracy"].is_number(), "{card}");
    assert_eq!(
        card["opening"]["eco"].as_str().map(str::len),
        Some(3),
        "{card}"
    );

    let bob_list = exercises(&server, &bob).await;
    let blunder = bob_list["exercises"]
        .as_array()
        .expect("exercises")
        .iter()
        .find(|entry| entry["ply"] == 6)
        .cloned()
        .expect("bob's Nf6 is kept as an exercise");
    assert_eq!(blunder["class"], "blunder");
    assert_eq!(blunder["side"], "black");
    assert_eq!(blunder["played_san"], "Nf6");
    assert_eq!(blunder["opponent"], "alice");
    assert_eq!(blunder["move_number"], 3);
    assert_eq!(
        blunder["fen"],
        "r1bqkbnr/pppp1ppp/2n5/4p2Q/2B1P3/8/PPPP1PPP/RNB1K1NR b KQkq - 3 3"
    );
    assert_ne!(blunder["lines"][0]["uci"][0], "g8f6");
    assert_eq!(blunder["attempts"], 0);
    assert_eq!(blunder["mastered"], false);
    assert!(bob_list["due"].as_u64().expect("due") >= 1);
    let carol_list = exercises(&server, &carol).await;
    assert_eq!(carol_list["total"], 0, "a spectator gets no exercise");

    let attempt = format!("/activities/chess/exercises/{result_id}/6/attempts");
    for invalid in [
        json!({ "solved": true, "streak": 4 }),
        json!({ "hinted": true }),
    ] {
        let (status, _) = server.post(&attempt, &bob, invalid).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    let (status, _) = server
        .post(&attempt, &carol, json!({ "solved": true }))
        .await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "someone else's exercise is not found"
    );
    let (status, _) = server
        .post(
            &format!("/activities/chess/exercises/{result_id}/301/attempts"),
            &bob,
            json!({ "solved": true }),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, failed) = server
        .post(&attempt, &bob, json!({ "solved": false }))
        .await;
    assert_eq!(status, StatusCode::OK, "{failed}");
    assert_eq!(
        (failed["attempts"].as_u64(), failed["streak"].as_u64()),
        (Some(1), Some(0))
    );
    let (status, solved) = server.post(&attempt, &bob, json!({ "solved": true })).await;
    assert_eq!(status, StatusCode::OK, "{solved}");
    assert_eq!(solved["streak"], 1);
    assert_eq!(solved["successes"], 1);
    let after = exercises(&server, &bob).await;
    assert_eq!(
        after["due"].as_u64().expect("due") + 1,
        bob_list["due"].as_u64().expect("due"),
        "a solved exercise waits for its next day"
    );
    assert!(solved["due_at"].as_i64().expect("due") > after["now"].as_i64().expect("now"));

    let (status, exported) = server.get("/users/@me/export", &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        exported["chess_exercises"]
            .as_array()
            .is_some_and(|list| list
                .iter()
                .any(|entry| entry["ply"] == 6 && entry["successes"] == 1)),
        "{exported}"
    );

    let dismiss = format!("/activities/chess/exercises/{result_id}/6");
    let (status, _) = server.call(Method::DELETE, &dismiss, &carol, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = server.call(Method::DELETE, &dismiss, &bob, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = server.call(Method::DELETE, &dismiss, &bob, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(!plies_of(&exercises(&server, &bob).await).contains(&(result_id, 6)));
    let (status, _) = server.post(&attempt, &bob, json!({ "solved": true })).await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "a dismissed exercise is gone"
    );

    sqlx::query("DELETE FROM chess_exercises WHERE user_id = ?")
        .bind(raw_id(bob.id))
        .execute(&server.state.db.pool)
        .await
        .expect("forgotten");
    let (status, _) = server
        .get(&format!("/activities/results/{result_id}/review"), &carol)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(exercises(&server, &carol).await["total"], 0);
    assert_eq!(exercises(&server, &bob).await["total"], 0);
    let (status, _) = server
        .get(&format!("/activities/results/{result_id}/review"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        plies_of(&exercises(&server, &bob).await).contains(&(result_id, 6)),
        "reading one's own review brings its exercises back"
    );

    let (status, gone) = server
        .call(
            Method::DELETE,
            "/users/@me",
            &alice,
            Some(json!({ "password": PASSWORD })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{gone}");
    let kept = exercises(&server, &bob).await;
    let opponent = kept["exercises"]
        .as_array()
        .expect("exercises")
        .iter()
        .find(|entry| entry["ply"] == 6)
        .map(|entry| entry["opponent"].clone())
        .expect("bob keeps his exercise");
    assert!(
        opponent
            .as_str()
            .is_some_and(|name| !name.is_empty() && name != "alice"),
        "{opponent}"
    );
    let _ = std::fs::remove_file(&log);
}

#[tokio::test]
async fn exercise_routes_are_bounded_and_belong_to_their_owner() {
    let server = spawn_server(None).await;
    let erin = server.register("erin").await;
    let empty = exercises(&server, &erin).await;
    assert_eq!(empty["exercises"], json!([]));
    assert_eq!(
        (
            empty["total"].as_u64(),
            empty["due"].as_u64(),
            empty["mastered"].as_u64()
        ),
        (Some(0), Some(0), Some(0))
    );
    let (status, _) = server
        .post(
            "/activities/chess/exercises/1/0/attempts",
            &erin,
            json!({ "solved": true }),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = server
        .call(
            Method::POST,
            "/activities/chess/exercises/1/2/attempts",
            &erin,
            Some(json!({ "solved": true, "hinted": false, "padding": "x".repeat(400) })),
        )
        .await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    let (status, _) = server
        .get(
            "/activities/12345/result",
            &Account {
                token: "nope".into(),
                id: erin.id,
            },
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let mut limited = false;
    for _ in 0..70 {
        let (status, _) = server.get("/activities/chess/exercises", &erin).await;
        if status == StatusCode::TOO_MANY_REQUESTS {
            limited = true;
            break;
        }
    }
    assert!(limited, "listing is rate limited");
}

#[tokio::test]
async fn the_end_screen_picks_the_game_of_its_match_and_conversations_and_robots_keep_their_bounds()
{
    let server = spawn_server(None).await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let frank = server.register("frank").await;
    let dave = server.register("dave").await;
    let (_, channel_id) = server.guild_channel(&alice, &[&bob, &frank]).await;
    let mut alice_ws = server.connect(&alice).await;
    let mut bob_ws = server.connect(&bob).await;
    let result_id = server
        .scholars_mate(channel_id, (&alice, &mut alice_ws), (&bob, &mut bob_ws))
        .await;
    let session_id = session_of(&server, result_id).await;
    let pool = &server.state.db.pool;
    let second = raw_id(result_id) + 17;
    sqlx::query(
        "INSERT INTO activity_results (id, session_id, activity_id, channel_id, guild_id, summary, created_at)
         SELECT ?, session_id, activity_id, channel_id, guild_id, json_set(summary, '$.match', 2), created_at + 1
         FROM activity_results WHERE id = ?",
    )
    .bind(second)
    .bind(raw_id(result_id))
    .execute(pool)
    .await
    .expect("second match archived");
    let second = Snowflake::from_u64(u64::try_from(second).expect("second id"));
    for (query, expected) in [
        ("?match=1", json!(result_id.to_string())),
        ("?match=2", json!(second.to_string())),
        ("?match=3", Value::Null),
        ("", json!(second.to_string())),
    ] {
        let (status, target) = server
            .get(&format!("/activities/{session_id}/result{query}"), &bob)
            .await;
        assert_eq!(status, StatusCode::OK, "{target}");
        assert_eq!(target["result_id"], expected, "{query}");
    }
    let (status, _) = server
        .get(&format!("/activities/{session_id}/result?match=deux"), &bob)
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, direct) = server
        .post("/dms", &alice, json!({ "recipient_ids": [frank.id] }))
        .await;
    assert_eq!(status, StatusCode::OK, "{direct}");
    let dm_id = direct["id"].snowflake().expect("dm id");
    let private = server
        .archive_copy(result_id, raw_id(result_id) + 29, dm_id, None)
        .await;
    for (account, expected) in [
        (&frank, json!(private.to_string())),
        (&bob, json!(private.to_string())),
        (&dave, Value::Null),
    ] {
        let (status, target) = server.get("/activities/1/result?match=1", account).await;
        assert_eq!(status, StatusCode::OK, "{target}");
        assert_eq!(target["result_id"], expected);
    }
    let card_path = format!("/activities/results/{private}/review/card");
    let (status, card) = server.get(&card_path, &frank).await;
    assert_eq!(status, StatusCode::OK, "{card}");
    assert_eq!(card["white"]["name"], "alice");
    assert_eq!(card["status"], Value::Null);
    let (status, _) = server.get(&card_path, &dave).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (status, application) = server
        .post("/applications", &alice, json!({ "name": "Coach" }))
        .await;
    assert_eq!(status, StatusCode::OK, "{application}");
    let token = format!("Bot {}", application["token"].as_str().expect("bot token"));
    let robot = Client::new();
    for (method, path) in [
        (Method::GET, "/activities/chess/exercises".to_string()),
        (
            Method::POST,
            format!("/activities/chess/exercises/{result_id}/6/attempts"),
        ),
        (
            Method::DELETE,
            format!("/activities/chess/exercises/{result_id}/6"),
        ),
        (Method::GET, card_path.clone()),
        (Method::GET, format!("/activities/{session_id}/result")),
    ] {
        let mut request = robot
            .request(method.clone(), server.url(&path))
            .header(AUTHORIZATION, &token);
        if method == Method::POST {
            request = request.json(&json!({ "solved": true }));
        }
        let response = request.send().await.expect("robot request");
        assert_eq!(
            response.status(),
            StatusCode::UNAUTHORIZED,
            "{method} {path}"
        );
    }
}
