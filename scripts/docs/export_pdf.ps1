# Export the project's Word documents to PDF with Microsoft Word, to check every page.
# Usage (from lite-code/):  powershell -File scripts/docs/export_pdf.ps1 -OutDir <folder> [-Names SRS,FSD]
# Opens each file read-only; never saves the .docx.
param(
    [Parameter(Mandatory = $true)][string]$OutDir,
    [string[]]$Names = @('Architecture', 'BRD', 'Document-Checklist', 'FSD', 'Project-Plan', 'SRS', 'Test-Plan')
)
$ErrorActionPreference = 'Stop'
# with -File, "-Names SRS,FSD" arrives as one string: split it
$Names = @($Names | ForEach-Object { $_ -split ',' } | Where-Object { $_ })
# COM needs plain strings, not PathInfo objects
$docs = [string](Resolve-Path (Join-Path $PSScriptRoot '..\..\..\docs'))
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$out = [string](Resolve-Path $OutDir)
$word = New-Object -ComObject Word.Application
$word.Visible = $false
$word.DisplayAlerts = 0  # no hidden dialog may block the run
try {
    foreach ($n in $Names) {
        $doc = $word.Documents.Open([string](Join-Path $docs "Lite-Code-$n.docx"), $false, $true)
        try {
            # 17 = PDF · 2 = page count statistic
            $doc.ExportAsFixedFormat([string](Join-Path $out "Lite-Code-$n.pdf"), 17, $false, 0, 0, 1, 1)
            "$n pages=" + $doc.ComputeStatistics(2)
        } finally { $doc.Close(0) }
    }
} finally { $word.Quit() }
