param([string]$Result, [int]$Seconds = 40)
Add-Type -AssemblyName System.Windows.Forms
$form = New-Object Windows.Forms.Form -Property @{ Text = 'Nova practice form'; Width = 420; Height = 260; TopMost = $true; StartPosition = 'CenterScreen' }
$label = New-Object Windows.Forms.Label -Property @{ Text = 'Shopping item'; Left = 20; Top = 20; Width = 200 }
$box = New-Object Windows.Forms.TextBox -Property @{ Left = 20; Top = 45; Width = 250; AccessibleName = 'Shopping item' }
$button = New-Object Windows.Forms.Button -Property @{ Text = 'Add item'; Left = 285; Top = 43; Width = 90 }
$list = New-Object Windows.Forms.ListBox -Property @{ Left = 20; Top = 85; Width = 355; Height = 100 }
$button.Add_Click({ [void]$list.Items.Add($box.Text); [IO.File]::AppendAllText($Result, $box.Text + "`n"); $box.Clear() })
$timer = New-Object Windows.Forms.Timer -Property @{ Interval = ($Seconds * 1000) }
$timer.Add_Tick({ $form.Close() })
$timer.Start()
$form.Controls.AddRange(@($label, $box, $button, $list))
$form.Add_Shown({ $form.Activate() })
[void]$form.ShowDialog()
