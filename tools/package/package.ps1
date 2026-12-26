# Builds the game to hand out: target\package\Emberfall-VERSION-windows.zip with
# Emberfall.exe, README.txt, Emberfall's LICENSE.txt and the licenses of the
# libraries built into it.
#
#   powershell -ExecutionPolicy Bypass -File tools\package\package.ps1
#
# The original game's files are never put in: whoever plays needs their own.

$ErrorActionPreference = "Stop"
$repo = Resolve-Path "$PSScriptRoot\..\.."
Set-Location $repo

cargo build --release --locked --package d1-game --bin emberfall
if ($LASTEXITCODE -ne 0) { throw "the build failed" }

$version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
$target = "$repo\target\package"
$folder = "$target\Emberfall"
$zip = "$target\Emberfall-$version-windows.zip"
if (Test-Path $target) { Remove-Item -Recurse -Force $target }
New-Item -ItemType Directory $folder | Out-Null
Copy-Item target\release\emberfall.exe $folder\Emberfall.exe
Copy-Item tools\package\README.txt $folder
Copy-Item LICENSE.md $folder\LICENSE.txt

# The libraries' licenses ask for their texts to come along. Most of them are
# the same few, so each text is written once, after everyone who uses it.
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { "$env:USERPROFILE\.cargo" }
$crates = cargo tree --locked --package d1-game --edges normal --prefix none --format "{p}|{l}" |
    Where-Object { $_ -match '^(\S+) v(\S+)[^|]*\|([^(]*)' -and $_ -notmatch '^d1-' } |
    ForEach-Object { "$($Matches[1])-$($Matches[2])|$($Matches[3].Trim())" } |
    Sort-Object -Unique
$users = [ordered]@{}
$list = foreach ($crate in $crates) {
    $name, $license = $crate.Split("|")
    "  $name ($license)"
    $source = Get-Item "$cargoHome\registry\src\*\$name" | Select-Object -First 1
    $files = Get-ChildItem $source -File |
        Where-Object { $_.Name -match '^(LICEN[CS]E|COPYING|NOTICE|UNLICENSE)' }
    foreach ($file in $files) {
        $text = [IO.File]::ReadAllText($file.FullName).Replace("`r`n", "`n").Trim()
        if (-not $users.Contains($text)) { $users[$text] = @() }
        $users[$text] += $name
    }
}
$line = "=" * 78
$texts = foreach ($text in $users.Keys) {
    "$line`n$($users[$text] -join ', ')`n$line`n`n$text`n"
}
$head = "Emberfall is built with these libraries. Thank you to everyone who made them!`n"
# The console's letters have a license of their own.
$font = [IO.File]::ReadAllText("$PWD\crates\render\src\plain_font.txt").Replace("`r`n", "`n")
$all = (@($head) + $list + @("") + $texts + @("$line`n$font")) -join "`n"
[IO.File]::WriteAllText("$folder\LICENSES.txt", $all.Replace("`n", "`r`n"))

Compress-Archive -Path $folder -DestinationPath $zip
Get-ChildItem $folder | ForEach-Object { "{0,12:N0}  {1}" -f $_.Length, $_.Name }
"{0,12:N0}  {1}" -f (Get-Item $zip).Length, $zip
