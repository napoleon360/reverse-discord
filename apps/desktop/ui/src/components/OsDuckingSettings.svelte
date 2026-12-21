<script lang="ts">
  import { osDucking, setOsDucking } from "../lib/osDucking";
  import RcordSlider from "./RcordSlider.svelte";
  import RcordSwitch from "./RcordSwitch.svelte";

  const prefs = $derived($osDucking);
</script>

<section
  class="block"
  id="settings-anchor-attenuation"
  aria-labelledby="voice-heading-attenuation"
  data-testid="voice-section-attenuation"
>
  <h3 id="voice-heading-attenuation">Atténuation des autres applications</h3>
  <div class="switch">
    <RcordSwitch
      label="Baisser les autres applications quand quelqu'un parle"
      hint="Le jeu, la musique ou le navigateur baissent doucement pendant que l'on vous parle, puis remontent. rcord et son moteur d'affichage ne sont jamais touchés, et les volumes d'origine reviennent à la fin de l'appel."
      checked={prefs.enabled}
      testid="attenuation-enabled"
      onchange={(on) => setOsDucking({ enabled: on })}
    />
  </div>
  <div class="switch">
    <RcordSwitch
      label="Baisser aussi quand vous parlez"
      checked={prefs.whenSelf}
      disabled={!prefs.enabled}
      testid="attenuation-self"
      onchange={(on) => setOsDucking({ whenSelf: on })}
    />
  </div>
  <RcordSlider
    label="Niveau d'atténuation"
    value={prefs.amount}
    min={0}
    max={100}
    step={5}
    disabled={!prefs.enabled}
    testid="attenuation-amount"
    format={(value) => `${value} %`}
    onchange={(value) => setOsDucking({ amount: value })}
  />
  <p class="ui-hint">
    Un volume que vous changez vous-même pendant l'atténuation est gardé tel quel. Après un arrêt brutal, les volumes
    sont remis au prochain démarrage de rcord.
  </p>
</section>

<style>
  .block {
    display: flex;
    flex-direction: column;
    gap: 14px;
    min-width: 0;
    padding-bottom: 24px;
    border-bottom: 1px solid var(--border-subtle);
    scroll-margin-top: 16px;
  }
  h3 {
    margin: 0;
    color: var(--text-strong);
    font-size: 1.125rem;
    font-weight: 700;
  }
  .switch {
    min-width: 0;
  }
  .ui-hint {
    margin: 0;
  }
</style>
