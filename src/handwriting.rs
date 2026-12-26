//! Offline Windows 10 & 11 Handwriting Recognizer bridge.
//! Uses Microsoft's built-in `Windows.UI.Input.Inking.InkRecognizerContainer` via a
//! persistent PowerShell host:
//! - Dynamically resolves `Windows.Foundation.Point` from `CreateStroke` metadata (works on Win10/11).
//! - Preserves true physical trackpad aspect ratio so letters aren't stretched horizontally.
//! - Supports tiny dot strokes (like `i` and `j`), returns top-3 candidates, and captures stderr.

use crate::core::Point;
use std::{
    io::{BufRead, BufReader, Read, Write},
    os::windows::process::CommandExt,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::{Mutex, OnceLock},
};

const SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
[Console]::InputEncoding = [System.Text.Encoding]::UTF8
try {
    Add-Type -AssemblyName System.Runtime.WindowsRuntime
    $null = [Windows.UI.Input.Inking.InkRecognizerContainer, Windows.UI.Input.Inking, ContentType=WindowsRuntime]
    $null = [Windows.UI.Input.Inking.InkStrokeContainer, Windows.UI.Input.Inking, ContentType=WindowsRuntime]
    $null = [Windows.UI.Input.Inking.InkStrokeBuilder, Windows.UI.Input.Inking, ContentType=WindowsRuntime]
    $probeBuilder = New-Object Windows.UI.Input.Inking.InkStrokeBuilder
    $createMethod = $probeBuilder.GetType().GetMethods() | Where-Object { $_.Name -eq 'CreateStroke' } | Select-Object -First 1
    $ptType = $createMethod.GetParameters()[0].ParameterType.GetGenericArguments()[0]
    $listType = [System.Collections.Generic.List`1].MakeGenericType($ptType)
    $ptCtor = $ptType.GetConstructor([type[]]@([double],[double]))
    $asTaskGeneric = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' })[0]
    function Await($op, $t) {
        $netTask = $asTaskGeneric.MakeGenericMethod($t).Invoke($null, @($op))
        $netTask.Wait(-1) | Out-Null
        return $netTask.Result
    }
    $rec = New-Object Windows.UI.Input.Inking.InkRecognizerContainer
    $recs = @($rec.GetRecognizers())
    if ($recs.Count -eq 0) { throw 'No Windows handwriting recognizer installed' }
    $preferred = $recs | Where-Object { $_.Name -match 'English \(US\)' } | Select-Object -First 1
    if (-not $preferred) { $preferred = $recs | Where-Object { $_.Name -match 'English' } | Select-Object -First 1 }
    if (-not $preferred) { $preferred = $recs[0] }
    $rec.SetDefaultRecognizer($preferred)
    [Console]::WriteLine('READY ' + $preferred.Name)
    [Console]::Out.Flush()
    while ($null -ne ($line = [Console]::ReadLine())) {
        try {
            $trim = $line.Trim()
            if ($trim.Length -eq 0) { [Console]::WriteLine('OK '); [Console]::Out.Flush(); continue }
            $container = New-Object Windows.UI.Input.Inking.InkStrokeContainer
            $builder = New-Object Windows.UI.Input.Inking.InkStrokeBuilder
            $strokes = $trim.Split('|')
            foreach ($st in $strokes) {
                if ($st.Length -eq 0) { continue }
                $pts = [Activator]::CreateInstance($listType)
                foreach ($pair in $st.Split(';')) {
                    $xy = $pair.Split(',')
                    if ($xy.Length -eq 2) {
                        $x = [double]::Parse($xy[0], [System.Globalization.CultureInfo]::InvariantCulture)
                        $y = [double]::Parse($xy[1], [System.Globalization.CultureInfo]::InvariantCulture)
                        $pts.Add($ptCtor.Invoke(@($x, $y)))
                    }
                }
                if ($pts.Count -ge 2) {
                    $stroke = $builder.CreateStroke($pts)
                    $container.AddStroke($stroke)
                }
            }
            if (@($container.GetStrokes()).Count -eq 0) { [Console]::WriteLine('OK '); [Console]::Out.Flush(); continue }
            $res = Await ($rec.RecognizeAsync($container, [Windows.UI.Input.Inking.InkRecognitionTarget]::All)) ([System.Collections.Generic.IReadOnlyList[Windows.UI.Input.Inking.InkRecognitionResult]])
            $words = @()
            $alt1 = @()
            $alt2 = @()
            foreach ($r in $res) {
                if ($null -eq $r) { continue }
                $cands = @($r.GetTextCandidates())
                if ($cands.Count -gt 0) {
                    $words += [string]$cands[0]
                    if ($cands.Count -gt 1) { $alt1 += [string]$cands[1] } else { $alt1 += [string]$cands[0] }
                    if ($cands.Count -gt 2) { $alt2 += [string]$cands[2] } else { $alt2 += [string]$cands[0] }
                }
            }
            $clean = { param($arr) (($arr -join ' ') -replace '[\r\n\t]', ' ').Trim() }
            $p0 = & $clean $words
            $p1 = & $clean $alt1
            $p2 = & $clean $alt2
            [Console]::WriteLine('OK ' + ($p0, $p1, $p2 -join [char]9))
            [Console]::Out.Flush()
        } catch {
            [Console]::WriteLine('ERR ' + ($_.Exception.Message -replace '[\r\n]', ' '))
            [Console]::Out.Flush()
        }
    }
} catch {
    [Console]::WriteLine('ERR ' + ($_.Exception.Message -replace '[\r\n]', ' '))
    [Console]::Out.Flush()
}
"#;

struct InkBridge {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    recognizer_name: String,
}

impl InkBridge {
    fn start() -> Result<Self, String> {
        let mut child = Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT])
            .creation_flags(0x0800_0000)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Failed to launch handwriting host: {e}"))?;
        let input = child.stdin.take().ok_or("Missing ink stdin")?;
        let mut output = BufReader::new(child.stdout.take().ok_or("Missing ink stdout")?);
        let mut stderr = child.stderr.take();

        // Skip any empty preamble lines or UTF-8 BOM from PowerShell hosts.
        let mut ready_line = String::new();
        for _ in 0..5 {
            ready_line.clear();
            let n = output
                .read_line(&mut ready_line)
                .map_err(|e| format!("Handwriting host read error: {e}"))?;
            if n == 0 {
                break;
            }
            let t = ready_line.trim_start_matches('\u{feff}').trim();
            if !t.is_empty() {
                if let Some(name) = t.strip_prefix("READY") {
                    return Ok(Self {
                        child,
                        input,
                        output,
                        recognizer_name: name.trim().to_string(),
                    });
                }
                return Err(format!("Handwriting engine unavailable: {t}"));
            }
        }
        let mut err_txt = String::new();
        if let Some(mut se) = stderr.take() {
            let _ = se.read_to_string(&mut err_txt);
        }
        let _ = child.kill();
        Err(if err_txt.trim().is_empty() {
            "Handwriting host exited before becoming ready.".into()
        } else {
            format!("Handwriting host failed: {}", err_txt.trim())
        })
    }

    fn recognize_candidates(&mut self, encoded: &str) -> Result<Vec<String>, String> {
        writeln!(self.input, "{encoded}")
            .and_then(|_| self.input.flush())
            .map_err(|e| format!("Handwriting write error: {e}"))?;
        let mut line = String::new();
        self.output
            .read_line(&mut line)
            .map_err(|e| format!("Handwriting read error: {e}"))?;
        let t = line.trim_start_matches('\u{feff}').trim();
        if let Some(rest) = t.strip_prefix("OK ") {
            let mut out = Vec::new();
            for part in rest.split('\t') {
                let s = part.trim();
                if !s.is_empty() && !out.iter().any(|x: &String| x == s) {
                    out.push(s.to_string());
                }
            }
            Ok(out)
        } else if t == "OK" {
            Ok(Vec::new())
        } else if let Some(err) = t.strip_prefix("ERR ") {
            Err(format!("Handwriting error: {err}"))
        } else {
            Err(format!("Unexpected handwriting reply: {t}"))
        }
    }
}

impl Drop for InkBridge {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

static INK: OnceLock<Mutex<Option<InkBridge>>> = OnceLock::new();

fn encode_strokes(strokes: &[Vec<Point>], aspect_x: f32) -> String {
    let ax = aspect_x.clamp(0.5, 8.0);
    let mut min_x = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for s in strokes {
        for p in s {
            if p.x.is_finite() && p.y.is_finite() {
                let px = p.x * ax;
                min_x = min_x.min(px);
                max_x = max_x.max(px);
                min_y = min_y.min(p.y);
                max_y = max_y.max(p.y);
            }
        }
    }
    if !min_x.is_finite() {
        return String::new();
    }
    // Preserve true physical proportions! Clamp scale so single tall letters stay comfortably sized
    // (~140 px tall) rather than stretched absurdly wide or compressed tiny.
    let span_x = (max_x - min_x).max(0.04);
    let span_y = (max_y - min_y).max(0.06);
    let scale = (960.0 / span_x).min(220.0 / span_y).max(40.0);

    let mut parts = Vec::with_capacity(strokes.len());
    for s in strokes {
        if s.is_empty() {
            continue;
        }
        // Duplicate single-tap dots (e.g. `i`, `j`, `.`) slightly so InkStrokeBuilder accepts them.
        let mut pts: Vec<String> = Vec::with_capacity(s.len().min(120) + 1);
        if s.len() == 1 {
            let x = 24.0 + (s[0].x * ax - min_x) * scale;
            let y = 24.0 + (s[0].y - min_y) * scale;
            pts.push(format!("{x:.1},{y:.1}"));
            pts.push(format!("{:.1},{:.1}", x + 0.8, y + 0.8));
        } else {
            let step = (s.len() / 120).max(1);
            for p in s.iter().step_by(step) {
                let x = 24.0 + (p.x * ax - min_x) * scale;
                let y = 24.0 + (p.y - min_y) * scale;
                pts.push(format!("{x:.1},{y:.1}"));
            }
            // Always include the exact final point so stroke tails/hooks aren't clipped.
            if let Some(last) = s.last() {
                let lx = 24.0 + (last.x * ax - min_x) * scale;
                let ly = 24.0 + (last.y - min_y) * scale;
                let tail = format!("{lx:.1},{ly:.1}");
                if pts.last() != Some(&tail) {
                    pts.push(tail);
                }
            }
        }
        if pts.len() >= 2 {
            parts.push(pts.join(";"));
        }
    }
    parts.join("|")
}

/// Pre-warms the offline Windows Ink host in the background so first recognition is instant (~20 ms).
pub fn warm_async() {
    std::thread::Builder::new()
        .name("fluxpad-ink-warm".into())
        .spawn(|| {
            let slot = INK.get_or_init(|| Mutex::new(None));
            if let Ok(mut guard) = slot.lock() {
                if guard.is_none() {
                    if let Ok(b) = InkBridge::start() {
                        *guard = Some(b);
                    }
                }
            }
        })
        .ok();
}

pub fn recognize_candidates(strokes: &[Vec<Point>], aspect_x: f32) -> Result<Vec<String>, String> {
    if strokes.is_empty() {
        return Ok(Vec::new());
    }
    let encoded = encode_strokes(strokes, aspect_x);
    if encoded.is_empty() {
        return Ok(Vec::new());
    }
    let slot = INK.get_or_init(|| Mutex::new(None));
    let mut guard = slot.lock().unwrap();
    if guard.is_none() {
        *guard = Some(InkBridge::start()?);
    }
    let res = guard.as_mut().unwrap().recognize_candidates(&encoded);
    if res.is_err() {
        *guard = None;
    }
    res
}

pub fn recognize_strokes(strokes: &[Vec<Point>], aspect_x: f32) -> Result<String, String> {
    Ok(recognize_candidates(strokes, aspect_x)?
        .into_iter()
        .next()
        .unwrap_or_default())
}

pub fn recognizer_name() -> Option<String> {
    let slot = INK.get()?;
    slot.lock()
        .ok()
        .and_then(|g| g.as_ref().map(|b| b.recognizer_name.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognize_handwritten_hi_and_hello_offline() {
        let hi = vec![
            vec![Point { x: 0.10, y: 0.15 }, Point { x: 0.10, y: 0.85 }],
            vec![Point { x: 0.10, y: 0.50 }, Point { x: 0.25, y: 0.50 }],
            vec![Point { x: 0.25, y: 0.15 }, Point { x: 0.25, y: 0.85 }],
            vec![Point { x: 0.36, y: 0.15 }, Point { x: 0.36, y: 0.85 }],
        ];
        let out_hi = recognize_strokes(&hi, 1.44).expect("HI should succeed");
        assert!(out_hi.to_ascii_uppercase().contains("HI"), "got {out_hi:?}");

        // Realistic human letter proportions on a 114x79 mm (1.44:1) trackpad (~0.55:1 W:H per letter)
        let hello = vec![
            // H
            vec![Point { x: 0.04, y: 0.25 }, Point { x: 0.04, y: 0.65 }],
            vec![Point { x: 0.04, y: 0.45 }, Point { x: 0.16, y: 0.45 }],
            vec![Point { x: 0.16, y: 0.25 }, Point { x: 0.16, y: 0.65 }],
            // E
            vec![Point { x: 0.22, y: 0.25 }, Point { x: 0.22, y: 0.65 }],
            vec![Point { x: 0.22, y: 0.25 }, Point { x: 0.34, y: 0.25 }],
            vec![Point { x: 0.22, y: 0.45 }, Point { x: 0.32, y: 0.45 }],
            vec![Point { x: 0.22, y: 0.65 }, Point { x: 0.34, y: 0.65 }],
            // L
            vec![Point { x: 0.40, y: 0.25 }, Point { x: 0.40, y: 0.65 }, Point { x: 0.51, y: 0.65 }],
            // L
            vec![Point { x: 0.57, y: 0.25 }, Point { x: 0.57, y: 0.65 }, Point { x: 0.68, y: 0.65 }],
            // O
            vec![
                Point { x: 0.81, y: 0.25 },
                Point { x: 0.74, y: 0.35 },
                Point { x: 0.74, y: 0.55 },
                Point { x: 0.81, y: 0.65 },
                Point { x: 0.89, y: 0.55 },
                Point { x: 0.89, y: 0.35 },
                Point { x: 0.81, y: 0.25 },
            ],
        ];
        let cands = recognize_candidates(&hello, 1.44).expect("HELLO should succeed");
        assert!(!cands.is_empty(), "expected candidates");
        assert!(
            cands[0].to_ascii_uppercase().contains("HELLO"),
            "got {cands:?}"
        );
    }
}
