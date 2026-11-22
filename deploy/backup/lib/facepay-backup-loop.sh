# facepay-backup-loop: scheduled backups for the stand.
# Sourced by its entry script: the functions, then the main sequence.

backup_loop_main() {
    TOOL_NAME=facepay-backup-loop
    . /usr/local/lib/facepay/facepay-backup-lib.sh

    interval="${FACEPAY_BACKUP_INTERVAL_SECONDS:-86400}"
    first_delay="${FACEPAY_BACKUP_FIRST_DELAY_SECONDS:-300}"

    [ "${interval}" -ge 60 ] 2>/dev/null || fail "FACEPAY_BACKUP_INTERVAL_SECONDS must be a whole number >= 60"
    [ "${first_delay}" -ge 0 ] 2>/dev/null || fail "FACEPAY_BACKUP_FIRST_DELAY_SECONDS must be a whole number >= 0"

    trap 'log info "stopping"; exit 0' INT TERM
    log info "scheduled backups every ${interval} s, the first in ${first_delay} s"
    sleep "${first_delay}" &
    wait $!

    while :; do
        if /usr/local/bin/facepay-backup; then
            log info "scheduled backup succeeded"
        else
            log error "scheduled backup FAILED; the next attempt is in ${interval} s"
        fi

        sleep "${interval}" &
        wait $!
    done
}
