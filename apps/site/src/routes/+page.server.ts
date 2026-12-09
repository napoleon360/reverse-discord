import { codeBlock } from '#lib/server/markdown.ts';
import nex from '../content/data/nex-commands.json';
import type { PageServerLoad } from './$types';

const BOT = `import os

from rcord_bot import EmbedBuilder, Interaction, RcordBot, SlashCommandBuilder

bot = RcordBot(os.environ["RCORD_BOT_TOKEN"], "{{origin}}", sync_commands=True)


@bot.slash(SlashCommandBuilder("ping", "Mesure la latence"))
async def ping(interaction: Interaction) -> None:
    await interaction.reply(embeds=[EmbedBuilder("Pong !", color=0x5865F2)])


bot.run()`;

const THEME = `:root {
  --rcord-bg-primary: #101418;
  --rcord-bg-secondary: #0b0e11;
  --rcord-brand: #3d7dff;
}`;

export const load: PageServerLoad = async () => ({
	bot: await codeBlock('python', BOT),
	theme: await codeBlock('css', THEME),
	nex: { commands: nex.commands.length, roots: nex.roots.map((root) => root.name) }
});
