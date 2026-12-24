# Optional integration for the current Windows user. No writes on first launch.
[CmdletBinding(SupportsShouldProcess)]
param([Parameter(Mandatory)][ValidateSet("Enable","Remove")] [string] $Action)
$ErrorActionPreference = 'Stop'
$program = (Get-Item -LiteralPath (Join-Path $PSScriptRoot "rubrix-launcher.exe")).FullName
$command = '"' + $program + '" --open "%1"'
$classes = "HKCU:\Software\Classes"
$owner = "Rubrix.Game.0"
$keys = @($owner, ".rbix", "rubrix")
if ($Action -eq "Enable") {
    foreach ($key in $keys) {
        if (Test-Path -LiteralPath "$classes\$key") {
            throw "$key is already registered. No associations changed. Open the game from Launcher."
        }
    }
    if ($PSCmdlet.ShouldProcess("This Windows profile", "Register .rbix and rubrix:// with $program")) {
        foreach ($key in $keys) {
            $base = "$classes\$key"
            New-Item -Path $base | Out-Null
            New-ItemProperty -LiteralPath $base -Name RubrixOwner -Value $program | Out-Null
            if ($key -eq ".rbix") {
                Set-Item -LiteralPath $base -Value $owner
            } else {
                if ($key -eq "rubrix") {
                    Set-Item -LiteralPath $base -Value "URL:Rubrix"
                    New-ItemProperty -LiteralPath $base -Name "URL Protocol" -Value "" | Out-Null
                } else {
                    Set-Item -LiteralPath $base -Value "Rubrix game"
                }
                New-Item -Path "$base\shell\open\command" -Force -Value $command | Out-Null
                New-Item -Path "$base\DefaultIcon" -Value ('"' + $program + '",0') | Out-Null
            }
        }
    }
} else {
    foreach ($key in $keys) {
        $base = "$classes\$key"
        if (-not (Test-Path -LiteralPath $base)) { continue }
        $entry = Get-Item -LiteralPath $base
        if ($entry.GetValue("RubrixOwner") -ne $program) { continue }
        if ($key -eq ".rbix") {
            if ($entry.GetValue("") -ne $owner) { continue }
        } elseif ((Get-Item -LiteralPath "$base\shell\open\command").GetValue("") -ne $command) { continue }
        if ($PSCmdlet.ShouldProcess($base, "Remove this copy's Rubrix registration")) {
            if ($key -ne ".rbix") {
                foreach ($suffix in @("shell\open\command","shell\open","shell","DefaultIcon")) {
                    $item = Get-Item -LiteralPath "$base\$suffix"
                    if ($item.SubKeyCount -eq 0 -and $item.ValueCount -le 1) { Remove-Item -LiteralPath $item.PSPath }
                }
            }
            if ($key -eq "rubrix") { Remove-ItemProperty -LiteralPath $base -Name "URL Protocol" }
            Remove-ItemProperty -LiteralPath $base -Name RubrixOwner
            $writable = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey("Software\Classes\$key", $true)
            try { $writable.DeleteValue("") } finally { $writable.Dispose() }
            if ($entry.SubKeyCount -eq 0 -and $entry.ValueCount -eq 0) { Remove-Item -LiteralPath $base }
        }
    }
}
