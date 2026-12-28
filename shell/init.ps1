# Swishell's side inside PowerShell. Swishell passes this text to powershell.exe when it opens a tab.
# It replaces the prompt and the input line: Swishell's window has its own input box and sends commands through a pipe.
# Only single quotes in here, and only .NET calls where speed matters.
$global:__ft=@{m=[string][char]27+']133;';i=$env:FT_I;b=[string][char]7;first=$true;x=$null;e=$null;bad=$false}
$c=[IO.Pipes.NamedPipeClientStream]::new('.',$env:FT_PIPE,[IO.Pipes.PipeDirection]::In);$c.Connect(5000)
$global:__ft.r=[IO.StreamReader]::new($c,[Text.UTF8Encoding]::new($false))
foreach ($n in 'FT_PIPE','FT_I') {[Environment]::SetEnvironmentVariable($n,$null)}
Remove-Variable c,n
# Writes a marker that Swishell takes out of the output. $v travels as base64.
$global:__ft.say={param($k,$v) $f=$global:__ft; [Console]::Write($f.m+$k+';'+$f.i+$(if ($null -ne $v) {';'+[Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes($v))})+$f.b)}
# Runs after each command: reports its result.
$global:__ft.prompt={ $ok=$?; $x=$global:LASTEXITCODE; $f=$global:__ft
  if ($f.first) {$f.first=$false} else {
    $e=if ($Error.Count) {$Error[0]}
    # A failed program leaves its exit code. A failed PowerShell command leaves an error instead, and an old exit code.
    $n=if ($f.bad) {'F'} elseif ($ok) {'0'} elseif ($x -and ($x -ne $f.x -or [object]::ReferenceEquals($e,$f.e))) {[string]$x} else {'F'}
    [Console]::Write($f.m+'D;'+$f.i+';'+$n+$f.b); $f.bad=$false }
  $global:LASTEXITCODE=$x; ' ' }
${function:global:prompt}=$global:__ft.prompt
function global:PSConsoleHostReadLine { Set-StrictMode -Off; $f=$global:__ft
  # Python environments and other tools replace the prompt. Take it back. P tells Swishell that the last row is that prompt.
  if ([string]${function:global:prompt} -ne [string]$f.prompt) {${function:global:prompt}=$f.prompt; [Console]::Write($f.m+'D;'+$f.i+';P'+$f.b)}
  # Keys that were typed during the last command and that no program read.
  $k=''; while ([Console]::KeyAvailable) {$q=[Console]::ReadKey($true).KeyChar; if ($q -ne [char]0) {$k+=$q}}
  if ($k) {& $f.say 'K' $k}
  $p=$ExecutionContext.SessionState.Path.CurrentLocation
  $d=if ($p.Provider.Name -eq 'FileSystem') {$p.ProviderPath} else {$p.Path}
  $v=if ($env:VIRTUAL_ENV) {[IO.Path]::GetFileName($env:VIRTUAL_ENV)} else {$env:CONDA_DEFAULT_ENV}
  & $f.say 'P' ($d+[char]10+[char]10+$v)
  & $f.say 'B' $null
  while ($true) { $m=$f.r.ReadLine(); if ($null -eq $m) {exit}
    $i=$m.IndexOf(';'); $t=[Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($m.Substring($i+1)))
    if ($m[0] -eq 'R') {
      $a=$null; $z=$null; [void][Management.Automation.Language.Parser]::ParseInput($t,[ref]$a,[ref]$z)
      $open=$false; foreach ($q in $z) {if ($q.IncompleteInput) {$open=$true}}
      if ($open) {& $f.say 'I' $null; & $f.say 'B' $null; continue}
      # A command with a syntax error never starts, and PowerShell reports it as a success.
      $f.bad=$z.Count -gt 0
      $f.x=$global:LASTEXITCODE; $f.e=if ($Error.Count) {$Error[0]}
      [Console]::Write([string][char]27+'[2J'+[char]27+'[H'+$f.m+'C;'+$f.i+$f.b); return $t }
    if ($m[0] -eq 'T') {
      # What PowerShell's own Tab key would offer.
      $x=$global:LASTEXITCODE; $r=$null; try {$r=TabExpansion2 -inputScript $t -cursorColumn ([int]$m.Substring(1,$i-1))} catch {}
      $o=[Text.StringBuilder]::new(); if ($r) {
        [void]$o.Append($r.ReplacementIndex).Append(' ').Append($r.ReplacementLength); $n=0
        foreach ($q in $r.CompletionMatches) { if (++$n -gt 200) {break}
          [void]$o.Append([char]10).Append($q.CompletionText).Append([char]31).Append($q.ListItemText).Append([char]31).Append($q.ResultType).Append([char]31).Append(([string]$q.ToolTip).Trim().Split([char]10)[0].Trim()) } }
      $global:LASTEXITCODE=$x; & $f.say 'T' $o.ToString() } } }
