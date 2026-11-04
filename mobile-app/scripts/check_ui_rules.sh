#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/../app/src/main/java" || exit 1
fail=0

echo "== Color(0x вне ui/theme =="
out=$(grep -rn "Color(0x" . --include=*.kt | grep -v "/ui/theme/" || true)
[ -n "$out" ] && { echo "$out"; fail=1; }

echo "== collectAsState() без Lifecycle =="
out=$(grep -rn "collectAsState()" . --include=*.kt || true)
[ -n "$out" ] && { echo "$out"; fail=1; }

echo "== RectF в ui/payment =="
out=$(grep -rn "RectF" ui/payment --include=*.kt || true)
[ -n "$out" ] && { echo "$out"; fail=1; }

echo "== Кириллица в строковых литералах (кроме превью и фейка) =="
out=$(grep -rnP '"[^"]*[А-Яа-яЁё][^"]*"' . --include=*.kt \
  | grep -v "Preview" | grep -v "FakeBiometricRepository" \
  | grep -vE '^\S+:[0-9]+:\s*(//|\*|/\*)' || true)
[ -n "$out" ] && { echo "$out"; fail=1; }

[ $fail -eq 0 ] && echo "OK: правила соблюдены" || echo "НАРУШЕНИЯ: см. выше"
exit $fail