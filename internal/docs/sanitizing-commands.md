# Команды полной очистки (санитайзинга) и пересборки проекта

> **Внимание:** команды ниже выполняют деструктивную очистку — переключаются на `main`, удаляют **все локальные и удалённые ветки кроме `main`**, сносят **все контейнеры, образы, тома, buildx-кэши и модели Docker**, останавливают Gradle, удаляют `web\*\node_modules`, выполняют `git clean -fdX` (удаляет все игнорируемые файлы, включая `target/`, `out/`, `dist/`, `.env`; вместе с `out/` пропадают сертификаты `out/pki/` и секреты стенда `out/stand/`, а также скачанные модели `*.onnx` и `*.pth` и `.claude/settings.local.json`), чистят хранилище `pnpm` и запускают `git gc --auto`.

## 1. Однострочная команда (PowerShell)

Запускать из корня репозитория:

```powershell
git checkout main; if ($LASTEXITCODE -ne 0) { Write-Warning "Switch to main failed — aborting"; return }; git fetch --prune origin; git pull --ff-only origin main; git worktree prune; git for-each-ref --format='%(refname:short)' refs/heads | ForEach-Object { $_.Trim() } | Where-Object { $_ -and $_ -ne 'main' } | ForEach-Object { git branch -D $_ }; git for-each-ref --format='%(refname:short)' refs/remotes/origin | ForEach-Object { $_.Trim() } | Where-Object { $_ -and $_ -notin @('origin', 'origin/HEAD', 'origin/main') } | ForEach-Object { $b = $_ -replace '^origin/',''; git push origin --delete $b }; git fetch --prune origin; Write-Host "-------------->>>>"; docker info *> $null; if ($LASTEXITCODE -eq 0) { docker ps -aq | Where-Object { $_ } | ForEach-Object { docker rm -f $_ }; docker system prune -a --volumes -f; docker volume prune -a -f; docker buildx ls --format "{{.Builder.Name}}" | ForEach-Object { $_.Trim().TrimEnd('*') } | Where-Object { $_ } | Select-Object -Unique | ForEach-Object { docker buildx history rm --all --builder $_; docker buildx prune -a -f --builder $_ }; docker model ls *> $null; if ($LASTEXITCODE -eq 0) { docker model unload --all; docker model ls -q | Where-Object { $_ } | ForEach-Object { docker model rm -f $_ } } } else { Write-Warning "Docker is not running — skipping Docker cleanup" }; Write-Host "-------------->>>>"; if (Test-Path .\mobile-app\gradlew.bat) { .\mobile-app\gradlew.bat --stop }; Get-ChildItem -Path .\web -Directory -ErrorAction SilentlyContinue | ForEach-Object { $nm = "web\$($_.Name)\node_modules"; if (Test-Path $nm) { cmd /c rmdir /s /q $nm } }; git clean -fdX; if (Get-Command pnpm -ErrorAction SilentlyContinue) { pnpm store prune }; git gc --auto
```

## 2. Полный интерактивный скрипт (PowerShell)

Можно сохранить как локальный `.ps1`-скрипт и запускать интерактивно (`.\cleanup.ps1`) или без подтверждения (`.\cleanup.ps1 -Force`):

```powershell
[CmdletBinding()]
param(
    [switch]$Force
)

Set-StrictMode -Version Latest

# --- Оформление вывода ---
function Write-Section {
    param([string]$Title)
    $line = '=' * 60
    Write-Host ""
    Write-Host $line -ForegroundColor Cyan
    Write-Host "  $Title" -ForegroundColor Cyan
    Write-Host $line -ForegroundColor Cyan
}

function Write-Step { param([string]$Message) Write-Host "  -> $Message" -ForegroundColor Gray }
function Write-Ok   { param([string]$Message) Write-Host "  [OK] $Message" -ForegroundColor Green }
function Write-Warn { param([string]$Message) Write-Host "  [WARN] $Message" -ForegroundColor Yellow }
function Write-Fail { param([string]$Message) Write-Host "  [ERR] $Message" -ForegroundColor Red }

$stopwatch = [System.Diagnostics.Stopwatch]::StartNew()

# --- Предварительные проверки ---
if (-not (Get-Command git -ErrorAction SilentlyContinue)) {
    Write-Fail "Git is not installed or not in PATH — aborting."
    return
}

$global:LASTEXITCODE = 0
$repoRoot = (git rev-parse --show-toplevel 2>$null)
if ($LASTEXITCODE -ne 0 -or [string]::IsNullOrWhiteSpace($repoRoot)) {
    Write-Fail "Current directory is not inside a Git repository — aborting."
    return
}
$repoRoot = $repoRoot.Trim()

# --- Подтверждение перед деструктивными действиями ---
if (-not $Force) {
    Write-Section "CLEANUP CONFIRMATION"
    Write-Host "  Repository : $repoRoot" -ForegroundColor White
    Write-Host "  Actions    :" -ForegroundColor White
    Write-Host "    - Switch to 'main', fast-forward pull, prune worktrees" -ForegroundColor DarkGray
    Write-Host "    - DELETE all local and remote ('origin') branches except 'main'" -ForegroundColor Yellow
    Write-Host "    - REMOVE all Docker containers, images, volumes, buildx cache & models" -ForegroundColor Yellow
    Write-Host "    - Stop Gradle, delete web\*\node_modules, run 'git clean -fdX' & prune pnpm" -ForegroundColor Yellow

    $dirtyTracked = @(git -C $repoRoot status --porcelain -uno 2>$null)
    if ($dirtyTracked.Count -gt 0) {
        Write-Host ""
        Write-Warn "Uncommitted changes detected in $($dirtyTracked.Count) tracked file(s)."
    }

    Write-Host ""
    $answer = Read-Host "  Proceed with full cleanup? [y/N]"
    if ($answer -notmatch '^(?i)y(es)?$') {
        Write-Warn "Aborted by user."
        return
    }
}

Push-Location -LiteralPath $repoRoot
try {
    # =========================================================================
    # [1/3] GIT: СИНХРОНИЗАЦИЯ И ОЧИСТКА ВЕТОК
    # =========================================================================
    Write-Section "[1/3] Git Sync & Branch Cleanup"

    Write-Step "Switching to 'main'..."
    git checkout main
    if ($LASTEXITCODE -ne 0) {
        Write-Fail "Switch to 'main' failed — aborting."
        return
    }

    Write-Step "Fetching and pruning 'origin'..."
    git fetch --prune origin
    if ($LASTEXITCODE -ne 0) {
        Write-Fail "git fetch failed — aborting before deleting branches."
        return
    }

    Write-Step "Fast-forwarding 'main' from 'origin/main'..."
    git pull --ff-only origin main
    if ($LASTEXITCODE -ne 0) {
        Write-Fail "git pull --ff-only failed — aborting before deleting branches."
        return
    }

    Write-Step "Pruning stale worktrees..."
    git worktree prune

    Write-Step "Deleting local branches (except 'main')..."
    $localBranches = @(
        git for-each-ref --format='%(refname:short)' refs/heads |
            Where-Object { -not [string]::IsNullOrWhiteSpace($_) } |
            ForEach-Object { $_.Trim() } |
            Where-Object { $_ -ne 'main' }
    )
    if ($localBranches.Count -gt 0) {
        foreach ($branch in $localBranches) {
            git branch -D -- $branch
        }
        Write-Ok "Deleted $($localBranches.Count) local branch(es)."
    } else {
        Write-Ok "No extra local branches to delete."
    }

    Write-Step "Deleting remote branches on 'origin' (except 'main')..."
    $remoteBranches = @(
        git for-each-ref --format='%(refname:short)' refs/remotes/origin |
            Where-Object { -not [string]::IsNullOrWhiteSpace($_) } |
            ForEach-Object { $_.Trim() } |
            Where-Object { $_ -notin @('origin', 'origin/HEAD', 'origin/main') } |
            ForEach-Object { $_ -replace '^origin/', '' } |
            Where-Object { $_ -and $_ -ne 'main' } |
            Select-Object -Unique
    )
    if ($remoteBranches.Count -gt 0) {
        foreach ($branch in $remoteBranches) {
            git push origin --delete "refs/heads/$branch"
        }
        Write-Ok "Deleted $($remoteBranches.Count) remote branch(es)."
    } else {
        Write-Ok "No extra remote branches to delete."
    }

    Write-Step "Final fetch --prune..."
    git fetch --prune origin
    Write-Ok "Git cleanup complete."

    # =========================================================================
    # [2/3] DOCKER: КОНТЕЙНЕРЫ, ОБРАЗЫ, ТОМА, BUILDX И МОДЕЛИ
    # =========================================================================
    Write-Section "[2/3] Docker Cleanup"

    if (-not (Get-Command docker -ErrorAction SilentlyContinue)) {
        Write-Warn "Docker CLI not found — skipping Docker cleanup."
    } else {
        $global:LASTEXITCODE = 0
        docker info 2>$null | Out-Null

        if ($LASTEXITCODE -eq 0) {
            Write-Step "Removing all containers..."
            $containers = @(
                docker ps -aq |
                    Where-Object { -not [string]::IsNullOrWhiteSpace($_) } |
                    ForEach-Object { $_.Trim() }
            )
            if ($containers.Count -gt 0) {
                foreach ($containerId in $containers) {
                    docker rm -f $containerId
                }
                Write-Ok "Removed $($containers.Count) container(s)."
            } else {
                Write-Ok "No containers to remove."
            }

            Write-Step "Pruning Docker system (images, networks, build cache, volumes)..."
            docker system prune -a --volumes -f

            Write-Step "Pruning remaining Docker volumes..."
            docker volume prune -a -f

            Write-Step "Cleaning Buildx history and caches..."
            $builders = @(
                docker buildx ls --format "{{.Builder.Name}}" |
                    Where-Object { -not [string]::IsNullOrWhiteSpace($_) } |
                    ForEach-Object { $_.Trim().TrimEnd('*') } |
                    Where-Object { $_ } |
                    Select-Object -Unique
            )
            foreach ($builder in $builders) {
                Write-Step "  Builder: $builder"
                docker buildx history rm --all --builder $builder
                docker buildx prune -a -f --builder $builder
            }

            $global:LASTEXITCODE = 0
            docker model ls 2>$null | Out-Null
            if ($LASTEXITCODE -eq 0) {
                Write-Step "Unloading and removing Docker models..."
                docker model unload --all
                $models = @(
                    docker model ls -q |
                        Where-Object { -not [string]::IsNullOrWhiteSpace($_) } |
                        ForEach-Object { $_.Trim() }
                )
                foreach ($model in $models) {
                    docker model rm -f $model
                }
                Write-Ok "Docker models cleaned."
            }

            Write-Ok "Docker cleanup complete."
        } else {
            Write-Warn "Docker is not running — skipping Docker cleanup."
        }
    }

    # =========================================================================
    # [3/3] ПРОЕКТ, ЗАВИСИМОСТИ И GIT GC
    # =========================================================================
    Write-Section "[3/3] Workspace, Dependencies & Git GC"

    $gradlewPath = Join-Path $repoRoot 'mobile-app\gradlew.bat'
    if (Test-Path -LiteralPath $gradlewPath) {
        Write-Step "Stopping Gradle daemon..."
        & $gradlewPath --stop
    }

    $webPath = Join-Path $repoRoot 'web'
    if (Test-Path -LiteralPath $webPath) {
        Write-Step "Removing web\*\node_modules..."
        $webDirs = @(Get-ChildItem -LiteralPath $webPath -Directory -ErrorAction SilentlyContinue)
        foreach ($dir in $webDirs) {
            $nm = Join-Path $dir.FullName 'node_modules'
            if (Test-Path -LiteralPath $nm) {
                Write-Step "  Removing: web\$($dir.Name)\node_modules"
                $proc = Start-Process -FilePath 'cmd.exe' `
                    -ArgumentList @('/c', 'rmdir', '/s', '/q', "`"$nm`"") `
                    -NoNewWindow -Wait -PassThru
                if ($proc.ExitCode -ne 0) {
                    Write-Warn "Failed to fully remove web\$($dir.Name)\node_modules (exit code $($proc.ExitCode))."
                }
            }
        }
    }

    Write-Step "Cleaning ignored files (git clean -fdX)..."
    git clean -fdX

    if (Get-Command pnpm -ErrorAction SilentlyContinue) {
        Write-Step "Pruning pnpm store..."
        pnpm store prune
    }

    Write-Step "Running git gc --auto..."
    git gc --auto

    Write-Ok "Workspace cleanup complete."
}
finally {
    Pop-Location
    $stopwatch.Stop()
    Write-Section ("DONE ({0:mm\:ss})" -f $stopwatch.Elapsed)
}
```

## 3. Быстрая пересборка проекта после очистки

```powershell
# 1. Rust workspace + Android + полная проверка качества (пересоберёт target/ и Gradle-кэш)
cargo xtask gate

# 2. Веб-консоль (установка зависимостей из lockfile, проверки и сборка)
pnpm --dir web/console install --frozen-lockfile
pnpm --dir web/console run check

# 3. Установка git-хуков (если сбрасывались)
cargo xtask install-hooks
```

Сборка и запуск демо-стенда Docker (если нужен стенд с нуля):

```bash
deploy/stand/facepay-stand up --host <адрес-стенда>
```
