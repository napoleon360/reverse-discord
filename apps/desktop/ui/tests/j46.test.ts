import assert from "node:assert/strict";
import test from "node:test";
import { REST_ROUTES, SDK_FEATURES, SNIPPET_TOPICS, snippet } from "../src/lib/devDocs.ts";

test("every SDK snippet is a complete program for both languages with the instance address", () => {
  assert.deepEqual(
    SNIPPET_TOPICS.map((topic) => topic.id),
    ["builders", "modal", "cogs", "voice"],
  );
  for (const topic of SNIPPET_TOPICS) {
    const ts = snippet(topic.id, "ts", "https://pi.local/api/v1/");
    const python = snippet(topic.id, "python", "https://pi.local/");
    assert.match(ts, /from "rcord-bot";/);
    assert.match(ts, /process\.env\.RCORD_URL \?\? "https:\/\/pi\.local"/);
    assert.match(ts, /syncCommands: true/);
    assert.match(ts, /await bot\.start\(\);\nconsole\.log\("prêt : tapez \//);
    assert.match(python, /^import (asyncio\nimport )?os\n/);
    assert.match(python, /from rcord_bot import /);
    assert.match(python, /os\.environ\.get\("RCORD_URL", "https:\/\/pi\.local"\)/);
    assert.match(python, /sync_commands=True/);
    assert.match(python, /print\("prêt : tapez \//);
    const name = topic.command.slice(1);
    assert.ok(ts.includes(`"${name}"`), `${topic.id} registers ${topic.command} in TypeScript`);
    assert.ok(python.includes(`"${name}"`), `${topic.id} registers ${topic.command} in Python`);
    assert.doesNotMatch(ts, /\\\$\{/);
  }
  assert.match(snippet("builders", "ts", "http://h:1"), /`Créneau choisi : \$\{interaction\.values\[0\]\}`/);
  assert.match(snippet("cogs", "ts", "http://h:1"), /class CounterCog implements Cog<RcordBot>/);
  assert.match(snippet("cogs", "python", "http://h:1"), /class CounterCog\(Cog\):[\s\S]*@slash\(SlashCommandBuilder\("compteur"/);
  assert.match(snippet("cogs", "python", "http://h:1"), /^import asyncio\nimport os\n/);
  assert.match(snippet("voice", "ts", "http://h:1"), /oggOpusPackets\(createReadStream\("musique\.opus"\)\)/);
  assert.match(snippet("voice", "python", "http://h:1"), /ogg_opus_packets\("musique\.opus"\)/);
  assert.match(snippet("modal", "python", "http://h:1"), /@bot\.modal\("candidature"\)/);
});

test("the developer docs list the J45 routes and what the SDK handles for the developer", () => {
  for (const path of ["/guilds/{id}/audit-logs", "/guilds/{id}/voice-states/{user_id}", "/guilds/{id}/invites[/{code}]", "/channels/{id}/threads · /threads/{id}"]) {
    assert.ok(
      REST_ROUTES.some((route) => route.path === path),
      `${path} is documented`,
    );
  }
  assert.deepEqual(
    SDK_FEATURES.map((row) => row.name),
    ["Débit REST", "Erreurs", "Gateway", "Plusieurs connexions", "Transport", "Cache", "Cogs et routeur", "Applications personnelles", "OAuth 2.0", "Composants v2", "Voix"],
  );
});
