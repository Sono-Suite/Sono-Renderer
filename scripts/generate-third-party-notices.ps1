param(
    [Parameter(Mandatory = $true)]
    [string]$OutputPath
)

$ErrorActionPreference = 'Stop'
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
Push-Location $repoRoot
try {
    $pythonCommand = Get-Command 'python' -ErrorAction SilentlyContinue
    $pythonPrefix = @()
    if (-not $pythonCommand) {
        $pythonCommand = Get-Command 'py' -ErrorAction SilentlyContinue
        if ($pythonCommand) {
            $pythonPrefix = @('-3')
        }
    }
    if (-not $pythonCommand) {
        throw 'Python 3.9 or later is required to generate release dependency notices.'
    }

    $generator = Join-Path $PSScriptRoot 'generate-third-party-notices.py'
    $outputFullPath = [System.IO.Path]::GetFullPath($OutputPath)
    & $pythonCommand.Source @pythonPrefix $generator `
        --target x86_64-pc-windows-msvc `
        --output $outputFullPath
    if ($LASTEXITCODE -ne 0) {
        throw 'Third-party notice generation failed.'
    }
} finally {
    Pop-Location
}
