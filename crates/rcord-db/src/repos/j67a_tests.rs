use super::attachments::{self, FileRevision, StoredAttachment};
use super::messages::{self, Rewritten};
use super::{dm_apps, dms, message_apps};
use crate::Db;
use rcord_proto::ids::{AttachmentId, ChannelId, MessageId, UserId};
use rcord_proto::interaction::{ActionRow, AppMessage, Button, ButtonStyle, Component};
use rcord_proto::layout::{
    Block, Container, FileDisplay, LayoutComponent, MediaGallery, MediaItem, MediaRef, TextDisplay,
    IS_COMPONENTS_V2,
};
use rcord_proto::rest::Message;
use rcord_proto::social::DmMessage;
use sqlx::SqlitePool;

const ROBOT: UserId = UserId::from_u64(3);
const ROOM: ChannelId = ChannelId::from_u64(200);
const LETTERS: ChannelId = ChannelId::from_u64(400);
const PAGE: MessageId = MessageId::from_u64(900);
const LETTER: MessageId = MessageId::from_u64(950);
const NONE: FileRevision<'_> = FileRevision {
    kept: None,
    added: &[],
    max: 10,
};

const PLACE: &str = "
    INSERT INTO users (id, username, username_canonical, password_hash)
        VALUES (1, 'alice', 'alice', 'h');
    INSERT INTO users (id, username, username_canonical, password_hash, is_bot)
        VALUES (3, 'robot', 'robot', '!', 1);
    INSERT INTO guilds (id, owner_id, name) VALUES (100, 1, 'Maison');
    INSERT INTO channels (id, guild_id, name, kind, position) VALUES (200, 100, 'general', 'text', 0);
    INSERT INTO messages (id, channel_id, author_id, content) VALUES (900, 200, 3, 'page');
    INSERT INTO dm_channels (id) VALUES (400);
    INSERT INTO dm_messages (id, dm_id, author_id, content) VALUES (950, 400, 3, 'lettre');";

fn told(content: &str) -> LayoutComponent {
    LayoutComponent::Block(Block::TextDisplay(TextDisplay {
        content: content.into(),
    }))
}

fn gallery(url: &str) -> LayoutComponent {
    LayoutComponent::Block(Block::MediaGallery(MediaGallery {
        items: vec![MediaItem {
            media: MediaRef { url: url.into() },
            ..MediaItem::default()
        }],
    }))
}

fn laid(layout: Vec<LayoutComponent>) -> AppMessage {
    AppMessage {
        layout,
        ..AppMessage::default()
    }
}

fn said(content: &str) -> Message {
    Message::plain(PAGE, ROOM, ROBOT, content)
}

fn letter(content: &str) -> DmMessage {
    DmMessage::plain(LETTER, LETTERS, ROBOT, content)
}

fn file(id: u64, name: &str, dm: bool) -> StoredAttachment {
    StoredAttachment {
        id: AttachmentId::from_u64(id),
        message_id: (!dm).then_some(PAGE),
        dm_message_id: dm.then_some(LETTER),
        uploader_id: Some(ROBOT),
        filename: name.into(),
        stored_name: id.to_string(),
        content_type: Some("image/png".into()),
        size_bytes: 12,
        width: Some(8),
        height: Some(8),
        thumb_path: None,
        duration_ms: None,
        waveform: None,
        spoiler: false,
        sensitive: false,
        encrypted: false,
        animated: false,
        description: None,
    }
}

async fn hold(pool: &SqlitePool, id: u64, name: &str, dm: bool) {
    let held = file(id, name, dm);
    sqlx::query(
        "INSERT INTO attachments (id, message_id, dm_message_id, uploader_id, filename, stored_name, content_type, size_bytes)
         VALUES (?, ?, ?, 3, ?, ?, 'image/png', 12)",
    )
    .bind(id as i64)
    .bind(held.message_id.map(|id| id.as_u64() as i64))
    .bind(held.dm_message_id.map(|id| id.as_u64() as i64))
    .bind(&held.filename)
    .bind(&held.stored_name)
    .execute(pool)
    .await
    .expect("a held file");
}

async fn place() -> Db {
    let db = Db::connect("sqlite::memory:").await.expect("database");
    sqlx::raw_sql(PLACE).execute(&db.pool).await.expect("place");
    db
}

async fn column(pool: &SqlitePool, sql: &str) -> String {
    sqlx::query_scalar::<_, String>(sql)
        .fetch_one(pool)
        .await
        .expect(sql)
}

#[tokio::test]
async fn an_old_row_keeps_its_bytes_and_a_layout_comes_back_whole() {
    let db = place().await;
    let pool = &db.pool;
    let rows = AppMessage {
        components: vec![ActionRow {
            components: vec![Component::Button(Button {
                style: ButtonStyle::Primary,
                label: Some("Oui".into()),
                emoji: None,
                custom_id: Some("oui".into()),
                url: None,
                disabled: false,
            })],
        }],
        ..AppMessage::default()
    };
    message_apps::insert(pool, PAGE, &rows).await.expect("rows");
    assert_eq!(
        column(pool, "SELECT components_json FROM message_app_data").await,
        r#"[{"components":[{"type":"button","style":"primary","label":"Oui","custom_id":"oui"}]}]"#
    );
    let mut listed = [said("page")];
    message_apps::attach(pool, &mut listed).await.expect("app");
    assert_eq!(listed[0].flags, 0);
    assert_eq!(listed[0].app.as_deref(), Some(&rows));

    let tree = laid(vec![told("Bonjour"), gallery("attachment://a.png")]);
    message_apps::insert(pool, PAGE, &tree).await.expect("tree");
    dm_apps::save(pool, LETTER, &tree).await.expect("dm tree");
    message_apps::attach(pool, &mut listed).await.expect("app");
    assert_eq!(listed[0].flags, IS_COMPONENTS_V2);
    assert_eq!(listed[0].app.as_deref(), Some(&tree));
    let mut letters = [letter("lettre")];
    dm_apps::attach(pool, &mut letters).await.expect("dm app");
    assert_eq!(letters[0].flags, IS_COMPONENTS_V2);
    assert_eq!(letters[0].app.as_deref(), Some(&tree));
}

#[tokio::test]
async fn an_edit_keeps_the_layout_and_never_loses_a_cited_file() {
    let db = place().await;
    let pool = &db.pool;
    hold(pool, 700, "a.png", false).await;
    hold(pool, 701, "b.png", false).await;
    let tree = laid(vec![told("Un"), gallery("attachment://a.png")]);
    assert_eq!(
        messages::rewrite_from_app(pool, &said("Un"), &tree, NONE)
            .await
            .expect("laid out"),
        Rewritten::Done(Vec::new())
    );
    assert!(!messages::edit(pool, &said("du texte")).await.expect("edit"));
    assert_eq!(
        messages::rewrite_from_app(pool, &said("carte"), &AppMessage::default(), NONE)
            .await
            .expect("locked"),
        Rewritten::Locked
    );
    let kept = [AttachmentId::from_u64(701)];
    let dropping = FileRevision {
        kept: Some(&kept),
        ..NONE
    };
    assert_eq!(
        messages::rewrite_from_app(pool, &said("Deux"), &tree, dropping)
            .await
            .expect("missing"),
        Rewritten::MissingFiles
    );
    assert_eq!(
        column(pool, "SELECT content FROM messages WHERE id = 900").await,
        "Un"
    );
    let held = attachments::for_messages(pool, &[PAGE])
        .await
        .expect("files");
    assert_eq!(held[&PAGE].len(), 2, "nothing is lost by a refused edit");
    let other = laid(vec![gallery("attachment://b.png")]);
    assert_eq!(
        messages::rewrite_from_app(pool, &said("Deux"), &other, dropping)
            .await
            .expect("replaced"),
        Rewritten::Done(vec!["700".into()])
    );
    sqlx::query("UPDATE messages SET deleted = 1 WHERE id = 900")
        .execute(pool)
        .await
        .expect("removed");
    assert_eq!(
        messages::rewrite_from_app(pool, &said("Trois"), &other, NONE)
            .await
            .expect("gone"),
        Rewritten::Gone
    );
}

#[tokio::test]
async fn a_hidden_file_is_veiled_and_a_cited_media_is_kept() {
    let db = place().await;
    let pool = &db.pool;
    hold(pool, 700, "a.png", false).await;
    hold(pool, 710, "fin.png", true).await;
    let hidden = |name: &str| {
        laid(vec![
            LayoutComponent::Container(Container {
                accent_color: None,
                spoiler: true,
                components: vec![Block::File(FileDisplay {
                    file: MediaRef {
                        url: format!("attachment://{name}"),
                    },
                    spoiler: false,
                })],
            }),
            gallery("/api/v1/app-media/0123456789abcdef?sig=ff"),
        ])
    };
    message_apps::insert(pool, PAGE, &hidden("a.png"))
        .await
        .expect("channel");
    assert!(
        dms::rewrite_rich_message(pool, &letter("a"), &hidden("fin.png"), &[])
            .await
            .expect("letter")
    );
    let veiled = || async {
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM attachments WHERE spoiler = 1")
            .fetch_one(pool)
            .await
            .expect("veiled")
    };
    assert_eq!(veiled().await, 2);
    let open = |name: &str| laid(vec![gallery(&format!("attachment://{name}"))]);
    message_apps::insert(pool, PAGE, &open("a.png"))
        .await
        .expect("channel");
    assert_eq!(veiled().await, 1, "a file shown again loses its veil");
    assert!(
        dms::rewrite_rich_message(pool, &letter("a"), &open("fin.png"), &[])
            .await
            .expect("letter")
    );
    assert_eq!(veiled().await, 0);
    sqlx::query("UPDATE attachments SET spoiler = 1")
        .execute(pool)
        .await
        .expect("veiled by hand");
    message_apps::insert(pool, PAGE, &open("a.png"))
        .await
        .expect("channel");
    assert_eq!(veiled().await, 2, "a veil the layout did not set stays");
    message_apps::insert(pool, PAGE, &hidden("a.png"))
        .await
        .expect("channel");
    sqlx::query("UPDATE messages SET spoiler = 1 WHERE id = 900")
        .execute(pool)
        .await
        .expect("spoiler message");
    message_apps::insert(pool, PAGE, &open("a.png"))
        .await
        .expect("channel");
    assert_eq!(veiled().await, 2, "a hidden message keeps its files hidden");
    message_apps::insert(pool, PAGE, &hidden("a.png"))
        .await
        .expect("channel");
    assert!(
        dms::rewrite_rich_message(pool, &letter("a"), &hidden("fin.png"), &[])
            .await
            .expect("letter")
    );
    assert!(
        !dms::rewrite_rich_message(pool, &letter("b"), &AppMessage::default(), &[])
            .await
            .expect("locked"),
        "a private layout stays a layout"
    );
    assert!(
        !dms::rewrite_rich_message(pool, &letter("b"), &hidden("absent.png"), &[])
            .await
            .expect("missing"),
    );
    let cited = message_apps::media_texts(pool, "/api/v1/app-media/")
        .await
        .expect("cited media");
    assert_eq!(cited.len(), 2, "{cited:?}");
}
