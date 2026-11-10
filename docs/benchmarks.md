# Benchmarks

Comparer rcord et Discord uniquement à protocoles identiques : mêmes deux PC, même réseau, même casque, 20 mesures, médiane + écart.

## Latence vocale bouche-à-oreille

1. Enregistrer le micro et la sortie simultanément.
2. Mesurer le décalage dans Audacity.
3. Cible locale : ≤ 80 ms (Opus 20 ms, Ethernet, 2 clients).
4. Cible Internet : ≤ 120 ms si RTT client–serveur ≤ 40 ms.

## Charge

- `tools/loadtest` : ≥ 200 WebSocket, CPU Pi &lt; 50 %.
- Salon vocal 10 participants : CPU Pi &lt; 40 %.
- Criterion : `cargo bench -p rcord-voice` (coût du routeur RTP).

## Réseau dégradé

`tools/scripts/netem.sh` : 30 ms de délai, 1–5 % de perte, gigue.
