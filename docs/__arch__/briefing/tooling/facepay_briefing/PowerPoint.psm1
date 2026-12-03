Set-StrictMode -Version 3.0
$ErrorActionPreference = "Stop"

$msoTrue = -1
$msoFalse = 0
$msoMedia = 16
$msoGroup = 6
$ppEffectFadeSmoothly = 3849
$ppMediaTaskStatusDone = 3
$ppMediaTaskStatusFailed = 4

function Get-ShapeTextLength($Shape) {
    $count = 0
    try {
        if ($Shape.HasTextFrame -eq $msoTrue -and $Shape.TextFrame.HasText -eq $msoTrue) {
            $count += $Shape.TextFrame.TextRange.Text.Length
        }
    }
    catch {
        Write-Verbose ("shape {0} has no readable text: {1}" -f $Shape.Name, $_.Exception.Message)
    }
    try {
        if ($Shape.HasTable -eq $msoTrue) {
            $table = $Shape.Table
            for ($row = 1; $row -le $table.Rows.Count; $row++) {
                for ($column = 1; $column -le $table.Columns.Count; $column++) {
                    $count += $table.Cell($row, $column).Shape.TextFrame.TextRange.Text.Length
                }
            }
        }
    }
    catch {
        Write-Verbose ("shape {0} has no readable table: {1}" -f $Shape.Name, $_.Exception.Message)
    }
    if ($Shape.Type -eq $msoGroup) {
        foreach ($item in $Shape.GroupItems) { $count += Get-ShapeTextLength $item }
    }
    return $count
}

function Use-PowerPoint([scriptblock]$Work) {
    $app = New-Object -ComObject PowerPoint.Application
    try { & $Work $app }
    finally {
        $app.Quit()
        [System.Runtime.InteropServices.Marshal]::ReleaseComObject($app) | Out-Null
    }
}

function Export-FacePaySlides {
    param(
        [Parameter(Mandatory = $true)][string]$Deck,
        [Parameter(Mandatory = $true)][string]$OutDir,
        [int]$Width = 1600,
        [int]$Height = 900
    )
    New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
    Use-PowerPoint {
        param($app)
        $pres = $app.Presentations.Open($Deck, $msoTrue, $msoFalse, $msoFalse)
        try {
            foreach ($slide in $pres.Slides) {
                $file = Join-Path $OutDir ("slide-{0:D2}.png" -f $slide.SlideIndex)
                $slide.Export($file, "PNG", $Width, $Height)
            }
            Write-Output ("exported {0} slides" -f $pres.Slides.Count)
        }
        finally { $pres.Close() }
    }
}

function New-FacePayWalkthrough {
    param(
        [Parameter(Mandatory = $true)][string]$Deck,
        [Parameter(Mandatory = $true)][string]$TimedCopy,
        [Parameter(Mandatory = $true)][string]$Video,
        [double]$MinSeconds = 6,
        [double]$MaxSeconds = 16,
        [double]$CharsPerSecond = 45,
        [double]$BaseSeconds = 4,
        [int]$TimeoutMinutes = 50
    )
    Copy-Item -LiteralPath $Deck -Destination $TimedCopy -Force
    Use-PowerPoint {
        param($app)
        $pres = $app.Presentations.Open($TimedCopy, $msoFalse, $msoFalse, $msoFalse)
        try {
            $total = 0.0
            foreach ($slide in $pres.Slides) {
                $chars = 0
                $media = 0.0
                foreach ($shape in $slide.Shapes) {
                    $chars += Get-ShapeTextLength $shape
                    if ($shape.Type -eq $msoMedia) {
                        $length = $shape.MediaFormat.Length / 1000.0
                        if ($length -gt $media) { $media = $length }
                    }
                }
                $seconds = [Math]::Min($MaxSeconds, [Math]::Max($MinSeconds, $BaseSeconds + $chars / $CharsPerSecond))
                if ($media -gt 0) { $seconds = [Math]::Max($media + 1.2, [Math]::Min($seconds, $media + 6)) }
                $transition = $slide.SlideShowTransition
                $transition.EntryEffect = $ppEffectFadeSmoothly
                $transition.Duration = 0.8
                $transition.AdvanceOnClick = $msoTrue
                $transition.AdvanceOnTime = $msoTrue
                $transition.AdvanceTime = [Math]::Round($seconds, 1)
                $total += $seconds
                Write-Output ("slide {0,2}: chars {1,4}, media {2,5:N1} s, shown {3,5:N1} s" -f $slide.SlideIndex, $chars, $media, $seconds)
            }
            Write-Output ("total {0:N0} s" -f $total)
            $pres.Save()
            $pres.CreateVideo($Video, $msoTrue, 6, 1080, 30, 90)
            $started = Get-Date
            while ($true) {
                Start-Sleep -Seconds 5
                $status = $pres.CreateVideoStatus
                if ($status -eq $ppMediaTaskStatusDone) { Write-Output "video done"; break }
                if ($status -eq $ppMediaTaskStatusFailed) { throw "video export failed" }
                if (((Get-Date) - $started).TotalMinutes -gt $TimeoutMinutes) { throw "video export timed out" }
            }
        }
        finally { $pres.Close() }
    }
}

Export-ModuleMember -Function Export-FacePaySlides, New-FacePayWalkthrough
