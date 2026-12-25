# Says where the tests crash on Windows, because their output does not.
#
# Usage: windows_crashes.ps1 keep|show
#
# `keep` asks Windows to write the memory of the programs that crash. `show` prints the stacks.

param([Parameter(Mandatory)][ValidateSet('keep', 'show')][string]$Action)

$folder = "$env:RUNNER_TEMP\dumps"

if ($Action -eq 'keep') {
    New-Item $folder -ItemType Directory -Force | Out-Null
    $key = 'HKLM:\SOFTWARE\Microsoft\Windows\Windows Error Reporting\LocalDumps'
    New-Item $key -Force | Out-Null
    New-ItemProperty $key -Name DumpFolder -PropertyType ExpandString -Value $folder -Force | Out-Null
    New-ItemProperty $key -Name DumpType -PropertyType DWord -Value 2 -Force | Out-Null
    exit 0
}

$libraries = "$env:GITHUB_WORKSPACE\build\dev\cargo\debug\deps"
$env:_NT_SYMBOL_PATH = "$libraries;srv*$env:RUNNER_TEMP\symbols*https://msdl.microsoft.com/download/symbols"
$debugger = 'C:\Program Files (x86)\Windows Kits\10\Debuggers\x64\cdb.exe'
foreach ($dump in Get-ChildItem "$folder\*.dmp") {
    "==== $($dump.Name)"
    & $debugger -z $dump.FullName -lines -c '.ecxr; r; k 60; ~*k 40; lm; q'
}
exit 0
