<script lang="ts">
  import { INTENT_FLAGS } from "../../lib/botKit";
  import {
    CLOSE_CODES,
    COMPONENT_FIELDS,
    DOC_SHELLS,
    EMBED_FIELDS,
    GATEWAY_OPCODES,
    MIGRATION_04_STEPS,
    MIGRATION_05_STEPS,
    MIGRATION_STEPS,
    QUICKSTART_STEPS,
    REST_ROUTES,
    SDK_EXAMPLES,
    SDK_FEATURES,
    SNIPPET_TOPICS,
    VOICE_STEPS,
    TOKEN_PLACEHOLDER,
    installCommand,
    instanceOrigin,
    quickstart,
    runCommand,
    snippet as topicSnippet,
  } from "../../lib/devDocs";
  import type { DocLanguage, MigrationStep, SdkExample } from "../../lib/devDocs";
  import CodeBlock from "../CodeBlock.svelte";

  type Props = { origin: string; gateway: string };

  let { origin, gateway }: Props = $props();

  const LANGUAGES: ReadonlyArray<{ id: DocLanguage; label: string; code: string; shell: string }> = [
    { id: "ts", label: "TypeScript", code: "ts", shell: "bash" },
    { id: "python", label: "Python", code: "python", shell: "bash" },
  ];

  let language = $state<DocLanguage>("ts");

  const chosen = $derived(LANGUAGES.find((entry) => entry.id === language) ?? LANGUAGES[0]);
  const base = $derived(instanceOrigin(origin));
  const snippet = $derived(quickstart(language, base));
</script>

<div class="docs code-samples" data-testid="developer-docs">
  <section class="block">
    <h3>Créer son premier bot en 5 minutes</h3>
    <p class="ui-hint">
      Instance : <code data-testid="docs-instance-url">{base}</code> · API REST <code>{base}/api/v1</code> · gateway
      <code>{gateway}</code>
    </p>
    <ol class="steps">
      {#each QUICKSTART_STEPS as step, index (index)}
        <li>{step}</li>
      {/each}
    </ol>
    <div class="languages" role="tablist" aria-label="Langage du SDK">
      {#each LANGUAGES as entry (entry.id)}
        <button
          type="button"
          role="tab"
          class="language"
          class:active={language === entry.id}
          aria-selected={language === entry.id}
          data-testid={`docs-lang-${entry.id}`}
          onclick={() => (language = entry.id)}
        >
          {entry.label}
        </button>
      {/each}
    </div>
    <p class="ui-label">1. Installer le SDK</p>
    <CodeBlock language={chosen?.shell ?? "bash"} text={installCommand(language)} />
    <p class="ui-label">2. Le robot complet ({language === "ts" ? "bot.ts" : "bot.py"})</p>
    <div data-testid="docs-snippet" data-language={language}>
      <CodeBlock language={chosen?.code ?? "ts"} text={snippet} />
    </div>
    <p class="ui-label">3. Le lancer</p>
    {#each DOC_SHELLS as shell (shell.id)}
      <p class="ui-hint">{shell.hint}</p>
      <div data-testid={`docs-run-${shell.id}`}>
        <CodeBlock language={shell.language} text={runCommand(language, base, shell.id)} />
      </div>
    {/each}
    <p class="ui-hint">Remplacez {TOKEN_PLACEHOLDER} par le jeton copié, entre les guillemets.</p>
    <p class="ui-hint">
      L'exemple complet du dépôt (sdk/ts/examples/starter-bot.ts, sdk/python/examples/starter_bot.py) ajoute la latence, un second
      bouton et la mise à jour du message au clic. Les SDK gèrent seuls le battement, la reprise de session et la reconnexion
      exponentielle.
    </p>
  </section>

  <section class="block" data-testid="docs-sdk">
    <h3>Aller plus loin avec le SDK</h3>
    <p class="ui-hint">
      Chaque extrait est un robot complet en {language === "ts" ? "TypeScript" : "Python"}, prêt à lancer comme le démarrage rapide. Le
      robot communautaire du dépôt (sdk/ts/examples/community-bot.ts, sdk/python/examples/community_bot.py) assemble tout : accueil,
      modération, tickets, candidatures, menu de rôles et radio.
    </p>
    {#each SNIPPET_TOPICS as topic (topic.id)}
      <div class="topic" data-testid={`docs-topic-${topic.id}`}>
        <h4>{topic.title}</h4>
        <p class="ui-hint">{topic.hint} Essai : <code>{topic.command}</code>.</p>
        <CodeBlock language={chosen?.code ?? "ts"} text={topicSnippet(topic.id, language, base)} />
      </div>
    {/each}
    <table data-testid="docs-sdk-features">
      <thead><tr><th>Domaine</th><th>Ce que le SDK fait pour vous</th></tr></thead>
      <tbody>
        {#each SDK_FEATURES as row (row.name)}
          <tr><td>{row.name}</td><td>{row.detail}</td></tr>
        {/each}
      </tbody>
    </table>
  </section>

  {#snippet exampleList(list: readonly SdkExample[])}
    {#each list as example (example.id)}
      <div class="topic" data-testid={`docs-example-${example.id}`}>
        <h4>{example.title}</h4>
        <p class="ui-hint">{example.hint}</p>
        <CodeBlock language={chosen?.code ?? "ts"} text={language === "ts" ? example.ts : example.python} />
      </div>
    {/each}
  {/snippet}
  {#snippet migrationList(steps: readonly MigrationStep[], prefix: string, from: string, to: string)}
    {#each steps as step, index (step.title)}
      <div class="topic" data-testid={`${prefix}-${index}`}>
        <h4>{step.title}</h4>
        <p class="ui-hint">{step.detail}</p>
        {#if step.before[language] !== "" && step.after[language] !== ""}
          <p class="ui-label">Avant ({from})</p>
          <CodeBlock language={chosen?.code ?? "ts"} text={step.before[language]} />
          <p class="ui-label">Après ({to})</p>
          <CodeBlock language={chosen?.code ?? "ts"} text={step.after[language]} />
        {/if}
      </div>
    {/each}
  {/snippet}
  <section class="block" data-testid="docs-sdk05">
    <h3>Nouveautés du SDK 0.5</h3>
    <p class="ui-hint">
      Composants v2 : un message entier mis en page, avec textes, images, fichiers et boutons. Plusieurs connexions : un grand robot
      répartit ses serveurs entre des parts (shards). Chaque extrait est exécuté tel quel par les tests du dépôt. Un robot 0.4 continue
      de fonctionner sans changement.
    </p>
    {@render exampleList(SDK_EXAMPLES.filter((example) => example.since === "0.5"))}
  </section>
  <section class="block" data-testid="docs-migration-05">
    <h3>Passer de la 0.4 à la 0.5</h3>
    <p class="ui-hint">Rien n'est à changer dans un robot 0.4. Voici ce qui compte si vous passez à plusieurs connexions.</p>
    {@render migrationList(MIGRATION_05_STEPS, "docs-migration-05", "0.4", "0.5")}
  </section>
  <section class="block" data-testid="docs-sdk04">
    <h3>Nouveautés du SDK 0.4</h3>
    <p class="ui-hint">
      Applications personnelles et aide OAuth 2.0. Chaque extrait est exécuté tel quel par les tests du dépôt.
    </p>
    <p class="ui-hint">
      Un site qui ouvre la page d'accord dans une petite fenêtre ne reçoit rien par <code>window.opener</code> : rcord coupe ce lien.
      Utilisez une redirection ordinaire vers votre adresse de retour.
    </p>
    {@render exampleList(SDK_EXAMPLES.filter((example) => example.since === "0.4"))}
  </section>
  <section class="block" data-testid="docs-migration-04">
    <h3>Passer de la 0.3 à la 0.4</h3>
    <p class="ui-hint">Un robot 0.3 qui ne propose rien aux personnes continue de fonctionner sans changement.</p>
    {@render migrationList(MIGRATION_04_STEPS, "docs-migration-04", "0.3", "0.4")}
  </section>
  <section class="block" data-testid="docs-sdk03">
    <h3>Le SDK par l'exemple</h3>
    <p class="ui-hint">
      Menus contextuels, réponses différées automatiques, fichiers, messages privés, permissions de salon, exclusions, journal
      d'audit, voix sur plusieurs serveurs et erreurs typées. Chaque extrait est exécuté tel quel par les tests du dépôt ; dans un
      gestionnaire, interaction est l'interaction reçue, et les identifiants (serveur, salon, membre) sont des chaînes.
    </p>
    {@render exampleList(SDK_EXAMPLES.filter((example) => example.since === undefined))}
  </section>
  <section class="block" data-testid="docs-migration">
    <h3>Passer de la 0.2 à la 0.3</h3>
    <p class="ui-hint">
      Les changements incompatibles, avec la façon de migrer ; le détail complet est dans sdk/ts/CHANGELOG.md et
      sdk/python/CHANGELOG.md.
    </p>
    {@render migrationList(MIGRATION_STEPS, "docs-migration", "0.2", "0.3")}
  </section>
  <section class="block">
    <h3>Intents</h3>
    <table data-testid="docs-intents">
      <thead><tr><th>Intent</th><th>Bit</th><th>Valeur</th><th>Événements</th></tr></thead>
      <tbody>
        {#each INTENT_FLAGS as flag (flag.key)}
          <tr>
            <td><code>{flag.key}</code></td>
            <td><code>1 &lt;&lt; {Math.log2(flag.bit)}</code></td>
            <td>{flag.bit}</td>
            <td>{flag.hint}</td>
          </tr>
        {/each}
      </tbody>
    </table>
    <p class="ui-hint">Par défaut, une application reçoit 513 (GUILDS + GUILD_MESSAGES). READY, RESUMED et INTERACTION_CREATE arrivent toujours.</p>
  </section>

  <section class="block">
    <h3>Routes REST</h3>
    <p class="ui-hint">En-tête <code>Authorization: Bot &lt;jeton&gt;</code>, corps JSON, identifiants en chaînes décimales. 20 requêtes par 10 secondes et par robot (429 <code>40029</code>).</p>
    <table data-testid="docs-routes">
      <thead><tr><th>Méthode</th><th>Route</th><th>Accès</th><th>Rôle</th></tr></thead>
      <tbody>
        {#each REST_ROUTES as route (route.method + route.path)}
          <tr>
            <td><code>{route.method}</code></td>
            <td><code>/api/v1{route.path}</code></td>
            <td>{route.who}</td>
            <td>{route.summary}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  </section>

  <section class="block">
    <h3>Gateway</h3>
    <p class="ui-hint">Trames JSON <code>{"{ op, d, s, t }"}</code> sur <code>{gateway}</code>.</p>
    <table data-testid="docs-opcodes">
      <thead><tr><th>Opcode</th><th>Usage</th></tr></thead>
      <tbody>
        {#each GATEWAY_OPCODES as row (row.name)}
          <tr><td><code>{row.name}</code></td><td>{row.detail}</td></tr>
        {/each}
      </tbody>
    </table>
    <table>
      <thead><tr><th>Fermeture</th><th>Que faire</th></tr></thead>
      <tbody>
        {#each CLOSE_CODES as row (row.name)}
          <tr><td><code>{row.name}</code></td><td>{row.detail}</td></tr>
        {/each}
      </tbody>
    </table>
  </section>

  <section class="block">
    <h3>Embeds</h3>
    <table data-testid="docs-embeds">
      <thead><tr><th>Champ</th><th>Règle</th></tr></thead>
      <tbody>
        {#each EMBED_FIELDS as row (row.name)}
          <tr><td><code>{row.name}</code></td><td>{row.detail}</td></tr>
        {/each}
      </tbody>
    </table>
  </section>

  <section class="block">
    <h3>Boutons et menus</h3>
    <table data-testid="docs-components">
      <thead><tr><th>Élément</th><th>Structure</th></tr></thead>
      <tbody>
        {#each COMPONENT_FIELDS as row (row.name)}
          <tr><td>{row.name}</td><td><code>{row.detail}</code></td></tr>
        {/each}
      </tbody>
    </table>
  </section>

  <section class="block">
    <h3>Voix des robots</h3>
    <table data-testid="docs-voice">
      <thead><tr><th>Étape</th><th>Détail</th></tr></thead>
      <tbody>
        {#each VOICE_STEPS as row (row.name)}
          <tr><td>{row.name}</td><td>{row.detail}</td></tr>
        {/each}
      </tbody>
    </table>
  </section>
</div>

<style>
  .docs {
    display: flex;
    flex-direction: column;
    gap: 22px;
    min-width: 0;
  }
  .block {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
  }
  h3 {
    margin: 0;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-md, 1rem);
  }
  h4 {
    margin: 0;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-sm, 0.875rem);
  }
  .topic {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }
  .steps {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: 0;
    padding-left: 20px;
    color: var(--rcord-text);
  }
  .languages {
    display: flex;
    gap: 6px;
  }
  .language {
    padding: 6px 12px;
    border: 1px solid var(--border-muted);
    border-radius: 999px;
    background: transparent;
    color: var(--rcord-text);
    cursor: pointer;
  }
  .language.active {
    border-color: var(--rcord-accent, var(--accent));
    color: var(--rcord-text-strong);
    font-weight: 600;
  }
  table {
    width: 100%;
    border-collapse: collapse;
    font-size: var(--rcord-font-size-sm);
  }
  th,
  td {
    padding: 6px 8px;
    border-bottom: 1px solid var(--border-muted);
    text-align: left;
    vertical-align: top;
  }
  th {
    color: var(--rcord-text-muted);
    font-weight: 600;
  }
  code {
    color: var(--rcord-text-strong);
    font-family: var(--rcord-font-mono, monospace);
    overflow-wrap: anywhere;
  }
</style>
