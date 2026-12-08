#!/bin/sh
# Prism pre-remove: delete the system-wide native messaging manifests.
for f in /etc/opt/chrome/native-messaging-hosts/br.destino.host.json \
         /etc/chromium/native-messaging-hosts/br.destino.host.json \
         /etc/opt/edge/native-messaging-hosts/br.destino.host.json \
         /usr/lib/mozilla/native-messaging-hosts/br.destino.host.json \
         /usr/lib64/mozilla/native-messaging-hosts/br.destino.host.json; do
  rm -f "$f"
done
exit 0
