use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail, ensure};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_CANCELLED, HANDLE, RPC_E_CHANGED_MODE, S_OK, VARIANT_FALSE, VARIANT_TRUE, WAIT_OBJECT_0,
};
use windows::Win32::NetworkManagement::WindowsFirewall::{
    INetFwPolicy2, INetFwRule, INetFwRules, NET_FW_ACTION_ALLOW, NET_FW_ACTION_BLOCK, NET_FW_PROFILE_TYPE2, NET_FW_PROFILE2_ALL,
    NET_FW_PROFILE2_DOMAIN, NET_FW_PROFILE2_PRIVATE, NET_FW_PROFILE2_PUBLIC, NET_FW_RULE_DIR_IN, NetFwPolicy2, NetFwRule,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance, CoInitializeEx, CoUninitialize, IDispatch,
};
use windows::Win32::System::Environment::ExpandEnvironmentStringsW;
use windows::Win32::System::Ole::IEnumVARIANT;
use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::{SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
use windows::core::{BSTR, HSTRING, Interface, PCWSTR, w};

use super::{LAST_PORT, PORT};

pub const RULE: &str = "Nova phone link";
pub const OPEN: &str = "--firewall-open";
pub const CLOSE: &str = "--firewall-close";
pub const CHECK: &str = "--firewall-check";

const TCP: i32 = 6;
const UDP: i32 = 17;
const ANY: i32 = 256;
const WAIT_MS: u32 = 60_000;
const PROFILES: [NET_FW_PROFILE_TYPE2; 3] = [NET_FW_PROFILE2_DOMAIN, NET_FW_PROFILE2_PRIVATE, NET_FW_PROFILE2_PUBLIC];

struct Com(bool);

impl Com {
    fn enter() -> Result<Self> {
        let result = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
        if result == RPC_E_CHANGED_MODE {
            return Ok(Self(false));
        }
        result.ok().context("Windows COM could not be started")?;
        Ok(Self(true))
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

#[derive(Debug, Clone)]
struct Fact {
    allow: bool,
    protocol: i32,
    profiles: i32,
    ports: String,
}

pub fn is_open(exe: &Path) -> bool {
    match look(exe) {
        Ok(open) => open,
        Err(e) => {
            tracing::warn!(error = %format!("{e:#}"), "cannot read the Windows Firewall");
            false
        }
    }
}

pub fn is_open_from_anywhere(exe: &Path) -> bool {
    let far = || -> Result<bool> {
        let _com = Com::enter()?;
        for rule in inbound(&unsafe { policy()?.Rules() }?, exe)? {
            let addresses = unsafe { rule.RemoteAddresses() }.map(|a| a.to_string()).unwrap_or_default();
            if unsafe { rule.Protocol()? } != UDP && unsafe { rule.Action()? } == NET_FW_ACTION_ALLOW && from_anywhere(&addresses) {
                return Ok(true);
            }
        }
        Ok(false)
    };
    is_open(exe) && far().unwrap_or(false)
}

fn from_anywhere(addresses: &str) -> bool {
    addresses.split(',').map(str::trim).any(|a| a == "*" || a.starts_with("100.64.0.0/"))
}

pub fn open(exe: &Path) -> Result<()> {
    let _com = Com::enter()?;
    let rules = unsafe { policy()?.Rules() }.context("cannot read the firewall rules")?;
    for rule in inbound(&rules, exe)? {
        if unsafe { rule.Action()? } == NET_FW_ACTION_BLOCK || unsafe { rule.Name()? } == RULE {
            delete(&rules, &rule)?;
        }
    }
    for protocol in [TCP, UDP] {
        unsafe {
            let rule: INetFwRule = CoCreateInstance(&NetFwRule, None, CLSCTX_INPROC_SERVER)?;
            rule.SetName(&BSTR::from(RULE))?;
            rule.SetDescription(&BSTR::from("Lets phones on your own network reach Nova."))?;
            rule.SetApplicationName(&BSTR::from(plain(exe).as_os_str().to_string_lossy().as_ref()))?;
            rule.SetProtocol(protocol)?;
            rule.SetLocalPorts(&BSTR::from(format!("{PORT}-{LAST_PORT}")))?;
            rule.SetRemoteAddresses(&BSTR::from(NEARBY))?;
            rule.SetDirection(NET_FW_RULE_DIR_IN)?;
            rule.SetProfiles(NET_FW_PROFILE2_ALL.0)?;
            rule.SetAction(NET_FW_ACTION_ALLOW)?;
            rule.SetEnabled(VARIANT_TRUE)?;
            rules.Add(&rule).context("Windows did not accept the firewall rule")?;
        }
    }
    Ok(())
}

pub fn close(exe: &Path) -> Result<()> {
    let _com = Com::enter()?;
    let rules = unsafe { policy()?.Rules() }.context("cannot read the firewall rules")?;
    for rule in inbound(&rules, exe)? {
        if unsafe { rule.Name()? } == RULE {
            delete(&rules, &rule)?;
        }
    }
    Ok(())
}

fn check(exe: &Path) -> Result<()> {
    let _com = Com::enter()?;
    let rules = unsafe { policy()?.Rules() }.context("cannot read the firewall rules")?;
    for rule in inbound(&rules, exe)? {
        if unsafe { rule.Name()? } == RULE {
            return Ok(());
        }
    }
    bail!("there is no rule of ours")
}

pub fn run_from_args() -> Option<i32> {
    let change: fn(&Path) -> Result<()> = std::env::args().skip(1).find_map(|arg| match arg.as_str() {
        OPEN => Some(open as fn(&Path) -> Result<()>),
        CLOSE => Some(close),
        CHECK => Some(check),
        _ => None,
    })?;
    let done = std::env::current_exe().map_err(Into::into).and_then(|exe| change(&exe));
    Some(i32::from(done.is_err()))
}

pub async fn request(exe: &Path, argument: &'static str) -> Result<bool> {
    ensure!(matches!(argument, OPEN | CLOSE), "unknown firewall change");
    let exe = exe.to_owned();
    tokio::task::spawn_blocking(move || elevate(&exe, argument)).await?
}

fn elevate(exe: &Path, argument: &str) -> Result<bool> {
    let _com = Com::enter()?;
    let file = HSTRING::from(exe);
    let argument = HSTRING::from(argument);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(argument.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    if let Err(e) = unsafe { ShellExecuteExW(&mut info) } {
        if e.code() == ERROR_CANCELLED.to_hresult() {
            return Ok(false);
        }
        return Err(e).context("Windows could not ask for permission");
    }
    ensure!(!info.hProcess.is_invalid(), "Windows did not start the firewall change");
    let process = Process(info.hProcess);
    if unsafe { WaitForSingleObject(process.0, WAIT_MS) } != WAIT_OBJECT_0 {
        bail!("the firewall change took too long");
    }
    let mut code = 1;
    unsafe { GetExitCodeProcess(process.0, &mut code) }?;
    Ok(code == 0)
}

struct Process(HANDLE);

impl Drop for Process {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

fn policy() -> Result<INetFwPolicy2> {
    unsafe { CoCreateInstance(&NetFwPolicy2, None, CLSCTX_INPROC_SERVER) }.context("the Windows Firewall does not answer")
}

fn look(exe: &Path) -> Result<bool> {
    let _com = Com::enter()?;
    let policy = policy()?;
    let current = unsafe { policy.CurrentProfileTypes() }?;
    let mut guarded = 0;
    for profile in PROFILES {
        if current & profile.0 == 0 || unsafe { policy.get_FirewallEnabled(profile) }? == VARIANT_FALSE {
            continue;
        }
        if unsafe { policy.get_BlockAllInboundTraffic(profile) }? != VARIANT_FALSE {
            return Ok(false);
        }
        guarded |= profile.0;
    }
    if guarded == 0 {
        return Ok(true);
    }
    let mut facts = Vec::new();
    for rule in inbound(&unsafe { policy.Rules() }?, exe)? {
        unsafe {
            if rule.Enabled()? == VARIANT_FALSE {
                continue;
            }
            facts.push(Fact {
                allow: rule.Action()? == NET_FW_ACTION_ALLOW,
                protocol: rule.Protocol()?,
                profiles: rule.Profiles()?,
                ports: rule.LocalPorts().map(|p| p.to_string()).unwrap_or_default(),
            });
        }
    }
    Ok(lets_in(&facts, guarded))
}

const NEARBY: &str = "LocalSubnet,100.64.0.0/10";

fn lets_in(facts: &[Fact], guarded: i32) -> bool {
    let applies = |fact: &Fact, protocol: i32| fact.protocol == protocol || fact.protocol == ANY;
    [TCP, UDP].into_iter().all(|protocol| {
        let relevant = || facts.iter().filter(move |f| applies(f, protocol) && f.profiles & guarded != 0);
        let blocked = relevant().any(|f| !f.allow);
        let allowed = relevant().filter(|f| covers(&f.ports)).fold(0, |all, f| all | f.profiles);
        !blocked && allowed & guarded == guarded
    })
}

fn covers(ports: &str) -> bool {
    ports.trim().is_empty()
        || ports.split(',').any(|part| {
            let part = part.trim();
            let range = part.split_once('-').and_then(|(from, to)| Some(from.trim().parse::<u16>().ok()?..=to.trim().parse::<u16>().ok()?));
            part == "*" || range.is_some_and(|r| r.contains(&PORT) && r.contains(&LAST_PORT))
        })
}

fn inbound(rules: &INetFwRules, exe: &Path) -> Result<Vec<INetFwRule>> {
    let wanted = key(&plain(exe));
    let mut found = Vec::new();
    unsafe {
        let list: IEnumVARIANT = rules._NewEnum()?.cast()?;
        loop {
            let mut item = [VARIANT::default()];
            let mut count = 0;
            let result = list.Next(&mut item, &mut count);
            if result != S_OK || count == 0 {
                result.ok().context("the firewall rules could not be read")?;
                return Ok(found);
            }
            let Ok(rule) = IDispatch::try_from(&item[0]).and_then(|r| r.cast::<INetFwRule>()) else {
                continue;
            };
            let Ok(application) = rule.ApplicationName() else {
                continue;
            };
            if !application.is_empty() && key(&expand(&application)) == wanted && rule.Direction()? == NET_FW_RULE_DIR_IN {
                found.push(rule);
            }
        }
    }
}

fn delete(rules: &INetFwRules, rule: &INetFwRule) -> Result<()> {
    let name = BSTR::from(format!("{RULE} {}", super::wire::hex(&super::identity::random::<16>()?)));
    unsafe {
        rule.SetName(&name)?;
        rules.Remove(&name)?;
    }
    Ok(())
}

fn plain(path: &Path) -> PathBuf {
    match path.to_string_lossy().strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC") => PathBuf::from(rest),
        _ => path.to_owned(),
    }
}

fn key(path: &Path) -> String {
    path.to_string_lossy().replace('/', "\\").to_lowercase()
}

fn expand(path: &BSTR) -> PathBuf {
    let source = HSTRING::from(path.to_string());
    let mut buffer = vec![0u16; 1024];
    let length = unsafe { ExpandEnvironmentStringsW(&source, Some(&mut buffer)) } as usize;
    if length == 0 || length > buffer.len() {
        return PathBuf::from(path.to_string());
    }
    PathBuf::from(String::from_utf16_lossy(&buffer[..length - 1]))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRIVATE: i32 = NET_FW_PROFILE2_PRIVATE.0;
    const PUBLIC: i32 = NET_FW_PROFILE2_PUBLIC.0;
    const ALL: i32 = NET_FW_PROFILE2_ALL.0;

    fn rule(allow: bool, protocol: i32, profiles: i32, ports: &str) -> Fact {
        Fact { allow, protocol, profiles, ports: ports.into() }
    }

    #[test]
    fn a_rule_must_cover_both_protocols_the_ports_and_the_current_network() {
        let ours = [rule(true, TCP, ALL, "47600-47609"), rule(true, UDP, ALL, "47600-47609")];
        assert!(lets_in(&ours, PUBLIC));
        assert!(lets_in(&ours, PUBLIC | PRIVATE));
        assert!(!lets_in(&ours[..1], PUBLIC));
        assert!(!lets_in(&[], PRIVATE));
        let popup = [rule(true, TCP, PRIVATE, "*"), rule(true, UDP, PRIVATE, "*")];
        assert!(lets_in(&popup, PRIVATE));
        assert!(!lets_in(&popup, PUBLIC));
        assert!(lets_in(&[rule(true, ANY, ALL, "")], PUBLIC));
        assert!(!lets_in(&[rule(true, TCP, ALL, "80"), rule(true, UDP, ALL, "47600-47609")], PUBLIC));
    }

    #[test]
    fn an_older_rule_for_the_home_network_only_is_noticed() {
        assert!(from_anywhere("*"));
        assert!(from_anywhere("100.64.0.0/255.192.0.0,LocalSubnet"));
        assert!(from_anywhere(NEARBY));
        assert!(!from_anywhere("LocalSubnet"));
    }

    #[test]
    fn a_block_rule_wins() {
        let mut rules = vec![rule(true, TCP, ALL, "*"), rule(true, UDP, ALL, "*"), rule(false, TCP, PUBLIC, "*")];
        assert!(!lets_in(&rules, PUBLIC));
        assert!(lets_in(&rules, PRIVATE));
        rules[2].protocol = ANY;
        assert!(!lets_in(&rules, PUBLIC));
    }

    #[test]
    fn paths_compare_the_way_windows_does() {
        let windows = std::env::var("SystemRoot").unwrap();
        assert_eq!(key(&expand(&BSTR::from(r"%SystemRoot%\Explorer.EXE"))), key(Path::new(&format!(r"{windows}\explorer.exe"))));
        assert_eq!(plain(Path::new(r"\\?\C:\Nova\nova.exe")), Path::new(r"C:\Nova\nova.exe"));
    }

    #[test]
    fn the_real_firewall_can_be_read_without_rights() {
        let started = std::time::Instant::now();
        let open = look(Path::new(r"C:\no\such\program.exe")).unwrap();
        println!("unknown program let in: {open}, read in {:?}", started.elapsed());
    }

    #[test]
    fn only_the_two_firewall_changes_can_be_requested() {
        let runtime = tokio::runtime::Builder::new_current_thread().build().unwrap();
        assert!(runtime.block_on(request(Path::new("nova.exe"), "--anything")).is_err());
    }
}
