# Builds the release and puts everything that belongs to it into "dist". With -Zip also an archive with its checksum.
param([switch]$Zip)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$dist = Join-Path $root 'dist'
Push-Location $root
try {
    # Without this, the program would hold folder names of the PC that builds it, and with them the name of the user.
    $cargo = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $HOME '.cargo' }
    $flags = ($cargo, 'cargo'), ($root, 'swishell'), ($HOME, 'home') | ForEach-Object { "'--remap-path-prefix=$($_[0])=$($_[1])'" }
    # The later rule wins, so the longest folders come last.
    [array]::Reverse($flags)
    cargo build --release --locked --config "target.x86_64-pc-windows-msvc.rustflags=[$($flags -join ',')]"
    if ($LASTEXITCODE) { throw 'The build failed.' }
    $target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $root 'target' }

    if (Test-Path $dist) { Remove-Item $dist -Recurse -Force }
    New-Item -ItemType Directory $dist, "$dist\fonts" | Out-Null
    Copy-Item "$target\release\swishell.exe", 'vendor\conpty\x64\conpty.dll', 'vendor\conpty\x64\OpenConsole.exe', 'assets\commands.txt' $dist
    Copy-Item 'assets\fonts\*' "$dist\fonts"
    Copy-Item 'LICENSE', 'THIRD-PARTY.md', 'TERMS.md', 'PRIVACY.md' $dist

    $version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
    if ($Zip) {
        $file = Join-Path $dist "..\swishell-$version-x64.zip"
        if (Test-Path $file) { Remove-Item $file }
        Compress-Archive "$dist\*" $file
        $file = Move-Item $file $dist -PassThru
        "$((Get-FileHash $file).Hash.ToLower())  $($file.Name)`n" | Out-File "$file.sha256" -Encoding ascii -NoNewline
    }
    Get-ChildItem $dist -Recurse -File | ForEach-Object { '{0,10:N0}  {1}' -f $_.Length, $_.FullName.Substring($dist.Length + 1) }
    Write-Host "Swishell $version is in $dist" -ForegroundColor Green
} finally {
    Pop-Location
}
