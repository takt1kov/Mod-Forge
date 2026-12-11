Add-Type -AssemblyName System.Drawing

$size = 1024
$bmp = New-Object System.Drawing.Bitmap($size, $size)
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
$g.TextRenderingHint = [System.Drawing.Text.TextRenderingHint]::AntiAlias

$bg = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(16, 18, 24))
$g.FillRectangle($bg, 0, 0, $size, $size)

$accent = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(207, 83, 80))
$g.FillRectangle($accent, 0, 892, $size, 132)

$font = New-Object System.Drawing.Font("Segoe UI", 330, [System.Drawing.FontStyle]::Bold)
$fg = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(231, 234, 240))
$fmt = New-Object System.Drawing.StringFormat
$fmt.Alignment = [System.Drawing.StringAlignment]::Center
$fmt.LineAlignment = [System.Drawing.StringAlignment]::Center
$rect = New-Object System.Drawing.RectangleF(0, -30, $size, 900)
$g.DrawString("MF", $font, $fg, $rect, $fmt)

$bmp.Save($args[0], [System.Drawing.Imaging.ImageFormat]::Png)
$g.Dispose()
$bmp.Dispose()
