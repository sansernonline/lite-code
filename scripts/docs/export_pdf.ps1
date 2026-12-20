# Export the project's Word documents to PDF with Microsoft Word, to check every page.
# Usage (from lite-code/):  powershell -File scripts/docs/export_pdf.ps1 -OutDir <folder> [-Names SRS,FSD]
# Opens each file read-only; never saves the .docx.
param(
    [Parameter(Mandatory = $true)][string]$OutDir,
    [string[]]$Names = @('Architecture', 'BRD', 'Document-Checklist', 'FSD', 'Project-Plan', 'SRS', 'Test-Plan')
)
$ErrorActionPreference = 'Stop'
$docs = Resolve-Path (Join-Path $PSScriptRoot '..\..\..\docs')
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$out = Resolve-Path $OutDir
$word = New-Object -ComObject Word.Application
$word.Visible = $false
try {
    foreach ($n in $Names) {
        $doc = $word.Documents.Open((Join-Path $docs "Lite-Code-$n.docx"), $false, $true)
        try {
            # 17 = PDF · 2 = page count statistic
            $doc.ExportAsFixedFormat((Join-Path $out "Lite-Code-$n.pdf"), 17)
            "$n pages=" + $doc.ComputeStatistics(2)
        } finally { $doc.Close(0) }
    }
} finally { $word.Quit() }
