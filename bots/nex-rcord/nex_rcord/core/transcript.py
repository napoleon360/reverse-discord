from __future__ import annotations

import html
from collections.abc import Callable
from dataclasses import dataclass, field

from .i18n import format_date

MESSAGES_MAX = 2000
CONTENT_MAX = 4000


@dataclass(frozen=True)
class TranscriptEmbed:
    title: str = ""
    description: str = ""
    fields: tuple[tuple[str, str], ...] = ()


@dataclass(frozen=True)
class TranscriptMessage:
    message_id: str
    author_id: str
    author_name: str
    bot: bool
    at: int
    content: str
    embeds: tuple[TranscriptEmbed, ...] = ()
    attachments: tuple[str, ...] = ()
    edited: bool = False
    spoiler: bool = False
    veiled_files: tuple[str, ...] = ()


@dataclass(frozen=True)
class TranscriptMeta:
    guild_name: str
    label: str
    category: str
    opener: str
    created_at: int
    closed_at: int
    closed_by: str
    reason: str | None
    claimed_by: str | None
    first_response: str | None
    locale: str
    truncated: bool = False
    extra: tuple[tuple[str, str], ...] = field(default_factory=tuple)


STYLE = (
    "body{margin:0;background:#16181d;color:#e6e8ee;font:15px/1.5 system-ui,-apple-system,'Segoe UI',sans-serif}"
    "header{padding:24px 32px;background:#1f2229;border-bottom:1px solid #30343d}"
    "h1{margin:0 0 12px;font-size:20px}"
    "dl{display:grid;grid-template-columns:max-content 1fr;gap:4px 16px;margin:0}"
    "dt{color:#a3a9b6}dd{margin:0}"
    "main{padding:16px 32px 48px}"
    "article{display:flex;gap:12px;padding:10px 0;border-bottom:1px solid #23262d}"
    ".avatar{flex:0 0 36px;height:36px;border-radius:50%;background:#3b4150;color:#fff;display:flex;align-items:center;justify-content:center;font-weight:600}"
    ".meta{color:#a3a9b6;font-size:13px}.name{color:#fff;font-weight:600;margin-right:8px}"
    ".tag{background:#5865f2;color:#fff;border-radius:4px;padding:0 4px;font-size:11px;margin-right:8px}"
    ".content{white-space:pre-wrap;word-break:break-word}"
    ".embed{border-left:4px solid #5865f2;background:#1f2229;border-radius:4px;padding:8px 12px;margin-top:6px}"
    ".embed b{display:block}.file{color:#c9cdd6;font-size:13px}"
    "summary{cursor:pointer;color:#c9cdd6}"
    "footer{padding:16px 32px;color:#a3a9b6;font-size:13px}"
)


def esc(text: str) -> str:
    return html.escape(text, quote=True)


def _initial(name: str) -> str:
    stripped = name.strip()
    return esc(stripped[0].upper()) if stripped else "?"


def _message(entry: TranscriptMessage, t: Callable[..., str], locale: str) -> str:
    parts = [
        "<article>",
        f'<div class="avatar" aria-hidden="true">{_initial(entry.author_name)}</div>',
        "<div>",
        '<div class="meta">',
        f'<span class="name">{esc(entry.author_name)}</span>',
        f'<span class="tag">{esc(t("tickets.transcript_bot"))}</span>' if entry.bot else "",
        f"<time>{esc(format_date(entry.at, locale))}</time>",
        f" · {esc(t('tickets.transcript_edited'))}" if entry.edited else "",
        "</div>",
    ]
    if entry.spoiler:
        parts.append(f"<details><summary>{esc(t('tickets.transcript_spoiler'))}</summary>")
    if entry.content:
        parts.append(f'<div class="content">{esc(entry.content[:CONTENT_MAX])}</div>')
    for embed in entry.embeds:
        inner: list[str] = []
        if embed.title:
            inner.append(f"<b>{esc(embed.title)}</b>")
        if embed.description:
            inner.append(f'<div class="content">{esc(embed.description[:CONTENT_MAX])}</div>')
        for name, value in embed.fields:
            inner.append(f'<div><b>{esc(name)}</b><span class="content">{esc(value)}</span></div>')
        if inner:
            parts.append(f'<div class="embed">{"".join(inner)}</div>')
    for name in entry.attachments:
        parts.append(f'<div class="file">📎 {esc(name)}</div>')
    for name in entry.veiled_files:
        shown = f'<div class="file">📎 {esc(name)}</div>'
        parts.append(shown if entry.spoiler else f"<details><summary>📎 {esc(t('tickets.transcript_spoiler_file'))}</summary>{shown}</details>")
    if entry.spoiler:
        parts.append("</details>")
    parts.append("</div></article>")
    return "".join(parts)


def render_transcript(meta: TranscriptMeta, messages: list[TranscriptMessage], t: Callable[..., str]) -> bytes:
    rows: list[tuple[str, str]] = [
        (t("tickets.field_category"), meta.category),
        (t("tickets.field_opener"), meta.opener),
        (t("tickets.field_opened"), format_date(meta.created_at, meta.locale)),
        (t("tickets.field_closed"), format_date(meta.closed_at, meta.locale)),
        (t("tickets.field_closed_by"), meta.closed_by),
        (t("tickets.field_reason"), meta.reason or t("tickets.no_reason")),
        (t("tickets.field_claimed"), meta.claimed_by or t("tickets.nobody")),
        (t("tickets.field_first_response"), meta.first_response or t("tickets.no_response")),
        (t("tickets.field_messages"), str(len(messages))),
        *meta.extra,
    ]
    title = t("tickets.transcript_title", label=meta.label, guild=meta.guild_name)
    body = "".join(_message(entry, t, meta.locale) for entry in messages[:MESSAGES_MAX])
    details = "".join(f"<dt>{esc(name)}</dt><dd>{esc(value)}</dd>" for name, value in rows)
    footer = t("tickets.transcript_truncated", maximum=MESSAGES_MAX) if meta.truncated else t("tickets.transcript_footer")
    lang = "fr" if meta.locale == "fr" else "en"
    document = (
        "<!DOCTYPE html>"
        f'<html lang="{lang}"><head><meta charset="utf-8">'
        "<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'; img-src 'none'; base-uri 'none'; form-action 'none'\">"
        '<meta name="viewport" content="width=device-width,initial-scale=1">'
        '<meta name="referrer" content="no-referrer">'
        f"<title>{esc(title)}</title><style>{STYLE}</style></head><body>"
        f"<header><h1>{esc(title)}</h1><dl>{details}</dl></header>"
        f"<main>{body or '<p>' + esc(t('tickets.transcript_empty')) + '</p>'}</main>"
        f"<footer>{esc(footer)}</footer>"
        "</body></html>"
    )
    return document.encode("utf-8")
