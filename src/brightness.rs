use std::{
    cell::RefCell,
    io::{BufRead, BufReader, Write},
    os::windows::process::CommandExt,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
};

// A persistent local Windows PowerShell CIM host provides the same WMI provider
// used by the desktop version. Only integer commands cross the pipe.
// Protocol:
//   "Q"         -> query current brightness ("OK <0..100>")
//   0..=100     -> set absolute brightness ("OK <0..100>")
//   -1100..-1000 / 1000..=1100 -> relative delta from current
const SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
try {
    $display = Get-CimInstance -Namespace root/wmi -ClassName WmiMonitorBrightness | Where-Object Active | Select-Object -First 1
    if (!$display) { throw 'No active WMI brightness display' }
    $instance = $display.InstanceName
    $method = Get-CimInstance -Namespace root/wmi -ClassName WmiMonitorBrightnessMethods | Where-Object InstanceName -eq $instance | Select-Object -First 1
    if (!$method) { throw 'Brightness method unavailable' }
    [Console]::WriteLine("READY $($display.CurrentBrightness)")
    while ($null -ne ($line = [Console]::ReadLine())) {
        try {
            $trim = $line.Trim()
            if ($trim -eq 'Q') {
                $cur = Get-CimInstance -Namespace root/wmi -ClassName WmiMonitorBrightness | Where-Object InstanceName -eq $instance | Select-Object -First 1
                if (!$cur) { throw 'Display disconnected' }
                [Console]::WriteLine("OK $($cur.CurrentBrightness)")
                continue
            }
            $n = 0
            if (![int]::TryParse($trim, [ref]$n)) { throw 'Invalid level' }
            if ($n -lt -100 -or $n -gt 100) {
                $current = Get-CimInstance -Namespace root/wmi -ClassName WmiMonitorBrightness | Where-Object InstanceName -eq $instance | Select-Object -First 1
                if (!$current) { throw 'Display disconnected' }
                if ($n -lt -100) { $target = [int]$current.CurrentBrightness + ($n + 1000) }
                else { $target = [int]$current.CurrentBrightness + ($n - 1000) }
            } else {
                $target = $n
            }
            $target = [Math]::Max(0, [Math]::Min(100, $target))
            $result = Invoke-CimMethod -InputObject $method -MethodName WmiSetBrightness -Arguments @{Timeout=[uint32]0;Brightness=[byte]$target}
            if ($result.ReturnValue -and $result.ReturnValue -ne 0) { throw 'Brightness provider rejected request' }
            [Console]::WriteLine("OK $target")
        } catch { [Console]::WriteLine('ERR ' + ($_.Exception.Message -replace '[\r\n]', ' ')) }
    }
} catch { [Console]::WriteLine('ERR ' + ($_.Exception.Message -replace '[\r\n]', ' ')) }
"#;

struct Bridge {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    initial: Option<i32>,
}

impl Bridge {
    fn start() -> Result<Self, String> {
        let mut child = Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT])
            .creation_flags(0x08000000)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| e.to_string())?;
        let input = child.stdin.take().ok_or("Missing brightness input")?;
        let output = BufReader::new(child.stdout.take().ok_or("Missing brightness output")?);
        let mut bridge = Self {
            child,
            input,
            output,
            initial: None,
        };
        let mut line = String::new();
        for _ in 0..5 {
            line.clear();
            let n = bridge.output.read_line(&mut line).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            let t = line.trim_start_matches('\u{feff}').trim();
            if !t.is_empty() {
                if let Some(rest) = t.strip_prefix("READY") {
                    bridge.initial = rest.trim().parse::<i32>().ok().map(|v| v.clamp(0, 100));
                    return Ok(bridge);
                }
                return Err(format!("Brightness bridge: {t}"));
            }
        }
        Err("Brightness bridge exited before ready.".into())
    }

    fn request(&mut self, cmd: &str) -> Result<i32, String> {
        writeln!(self.input, "{cmd}")
            .and_then(|_| self.input.flush())
            .map_err(|e| e.to_string())?;
        let mut line = String::new();
        self.output
            .read_line(&mut line)
            .map_err(|e| e.to_string())?;
        let actual = line
            .trim()
            .strip_prefix("OK ")
            .ok_or_else(|| format!("Brightness bridge: {}", line.trim()))?
            .parse::<i32>()
            .map_err(|e| e.to_string())?;
        Ok(actual.clamp(0, 100))
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

thread_local! {
    static BRIDGE: RefCell<Option<Bridge>> = const { RefCell::new(None) };
}

fn with_bridge<T>(f: impl FnOnce(&mut Bridge) -> Result<T, String>) -> Result<T, String> {
    BRIDGE.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.is_none() {
            *slot = Some(Bridge::start()?);
        }
        let result = f(slot.as_mut().unwrap());
        if result.is_err() {
            *slot = None;
        }
        result
    })
}

/// Pre-warms the PowerShell CIM bridge on the calling thread and returns current brightness %.
pub fn warm() -> Result<i32, String> {
    BRIDGE.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.is_none() {
            *slot = Some(Bridge::start()?);
        }
        if let Some(b) = slot.as_ref() {
            if let Some(val) = b.initial {
                return Ok(val);
            }
        }
        let result = slot.as_mut().unwrap().request("Q");
        if result.is_err() {
            *slot = None;
        }
        result
    })
}

pub fn set_value(percent: i32) -> Result<i32, String> {
    let clamped = percent.clamp(0, 100);
    let cmd = clamped.to_string();
    with_bridge(|b| b.request(&cmd))
}

pub fn change_value(delta: i32) -> Result<i32, String> {
    let encoded = if delta < 0 {
        -1000 + delta.clamp(-100, 0)
    } else {
        1000 + delta.clamp(0, 100)
    };
    let cmd = encoded.to_string();
    with_bridge(|b| b.request(&cmd))
}

pub fn set(percent: i32) -> Result<String, String> {
    set_value(percent).map(|v| format!("Brightness {v}%"))
}
