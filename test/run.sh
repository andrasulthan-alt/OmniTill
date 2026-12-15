#!/bin/bash
# Runs every test against a throw-away PostgreSQL. Needs: cargo xtask build (done before), PostgreSQL 15+,
# PostgREST 12+, Node 18+, Python with Playwright and Pillow.
set -euo pipefail
export TZ=Asia/Jakarta   # the time zone of the sample business
cd "$(dirname "$0")/.."
[ -f dist/omnitill_bg.wasm ] || { echo "Run 'cargo xtask build' first."; exit 1; }
PG=${PG_BIN:-$(ls -d /usr/lib/postgresql/*/bin | sort -V | tail -1)}
TMP=$(mktemp -d)
# PostgreSQL refuses to run as root
as() { if [ "$(id -u)" = 0 ]; then su postgres -s /bin/bash -c "$*"; else bash -c "$*"; fi; }
[ "$(id -u)" = 0 ] && chown postgres "$TMP"
REST_PID=
stop() {
  pkill -f "node .*mock-supabase.js" || true
  [ -n "$REST_PID" ] && kill "$REST_PID" 2>/dev/null || true
  as "$PG/pg_ctl -D $TMP/data -m immediate stop" >/dev/null 2>&1 || true
  rm -rf "$TMP"
}
trap stop EXIT
as "$PG/initdb -D $TMP/data -A trust -U postgres" >/dev/null
as "$PG/pg_ctl -w -D $TMP/data -o '-p 54329 -k /tmp' -l $TMP/log start" >/dev/null
[ -d test/node_modules ] || (cd test && npm install --silent)

echo "== database rules"
bash test/reset.sh empty
# ids, receipt numbers and times differ on every run
clean() { grep -vE '^(CONTEXT|psql:.*NOTICE)' | sed -E 's/psql:[^ ]+ //; s/[0-9a-f]{8}-[0-9a-f-]{27}/ID/g; s/OT-[0-9]{6}-[0-9A-F]{5}/NO/g; s/"[0-9]{4}-[0-9]{2}-[0-9]{2}T[^"]*"/"TIME"/g'; }
psql -h /tmp -p 54329 -U postgres -d ot -At -f test/db_test.sql 2>&1 | clean > "$TMP/db.txt"
if [ "${1:-}" = "--accept" ]; then cp "$TMP/db.txt" test/db_test.expected; fi
diff test/db_test.expected "$TMP/db.txt" && echo "same as expected"

echo "== many tills at once"
bash test/concurrency.sh | tee "$TMP/conc.txt"
grep -qx '1|20|20' "$TMP/conc.txt"

echo "== upgrade script"
psql -h /tmp -p 54329 -U postgres -d ot -v ON_ERROR_STOP=1 -q -f supabase/migrations/003_shift_cash_and_function_rights.sql 2>&1 | grep -v NOTICE || true

postgrest test/postgrest.conf > "$TMP/rest.log" 2>&1 & REST_PID=$!
sleep 2
for t in e2e e2e_photos; do
  echo "== $t"
  bash test/restart.sh
  python3 "test/$t.py"
done
