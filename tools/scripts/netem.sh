#!/usr/bin/env bash
set -euo pipefail
# Degraded network on the Pi NIC (example: eth0).
DEV="${1:-eth0}"
sudo tc qdisc add dev "$DEV" root netem delay 30ms 10ms loss 1%
echo "netem applied on $DEV — remove with: sudo tc qdisc del dev $DEV root"
