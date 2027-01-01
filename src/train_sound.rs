//! Sounds for the trains that come with the program, taken from a train of Microsoft Train
//! Simulator or Open Rails the user has: its `.sms` says which sound runs at which speed, how
//! loud and how fast, and that is written again the way the game reads it. They stay on his
//! computer. Those that come with the program (the horn, the doors, the brake: Riche's) are
//! used until then.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use crate::i18n::tr;

/// Where they lie in the trains' folder.
pub const FOLDER: &str = "sound";
/// Where those that come with the program lie.
pub const OWN: &str = "sound_oa";
/// The same for those a diesel locomotive pulls: taken from another, and those of the program
/// (the engine and the air are Ron Furto's, as he made them and with his readme beside them).
pub const DIESEL: &str = "sound_diesel";
pub const OWN_DIESEL: &str = "sound_rf";
const HEAD: &str = "toshiba_punta.cfg";
const REST: &str = "toshiba_coche.cfg";

/// A file of brackets: a word, or a list with a name.
#[derive(Debug, Clone, PartialEq)]
enum Node {
    Word(String),
    List(String, Vec<Node>),
}

impl Node {
    fn named(&self, n: &str) -> Option<&[Node]> {
        match self { Node::List(name, of) if name.eq_ignore_ascii_case(n) => Some(of), _ => None }
    }
}

fn find<'a>(of: &'a [Node], n: &str) -> Option<&'a [Node]> {
    of.iter().find_map(|x| x.named(n))
}

fn numbers(of: &[Node]) -> Vec<f64> {
    of.iter().filter_map(|n| match n { Node::Word(w) => w.parse().ok(), _ => None }).collect()
}

/// The text of a file, in two bytes a letter or in one.
fn text(b: &[u8]) -> String {
    match b {
        [0xFF, 0xFE, rest @ ..] => String::from_utf16_lossy(&rest.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()),
        _ => b.iter().map(|c| *c as char).collect(),
    }
}

/// Its brackets. (Some are left open in files that the simulators read all the same.)
fn read(s: &str) -> Vec<Node> {
    let mut words: Vec<(String, bool)> = Vec::new();
    let (mut word, mut quoted) = (String::new(), false);
    for c in s.chars() {
        if quoted {
            if c == '"' { quoted = false; words.push((std::mem::take(&mut word), true)) } else { word.push(c) }
        } else if c == '"' || c == '(' || c == ')' || c.is_whitespace() {
            if !word.is_empty() { words.push((std::mem::take(&mut word), false)) }
            match c { '"' => quoted = true, '(' | ')' => words.push((c.to_string(), false)), _ => {} }
        } else { word.push(c) }
    }
    if !word.is_empty() { words.push((word, false)) }
    let mut open: Vec<(String, Vec<Node>)> = vec![(String::new(), Vec::new())];
    for (w, quoted) in words {
        if quoted || (w != "(" && w != ")") { open.last_mut().unwrap().1.push(Node::Word(w)); continue }
        if w == "(" {
            let name = match open.last_mut().unwrap().1.pop() { Some(Node::Word(n)) => n, Some(x) => { open.last_mut().unwrap().1.push(x); String::new() } None => String::new() };
            open.push((name, Vec::new()));
        } else if open.len() > 1 {
            let (n, of) = open.pop().unwrap();
            open.last_mut().unwrap().1.push(Node::List(n, of));
        }
    }
    while open.len() > 1 { let (n, of) = open.pop().unwrap(); open.last_mut().unwrap().1.push(Node::List(n, of)) }
    open.pop().unwrap().1
}

/// A sound that runs on and on while the train does.
#[derive(Debug, Clone, PartialEq, Default)]
struct Loop {
    file: String,
    volume: f64,
    /// How loud at which speed (km/h).
    loud: Vec<(f64, f64)>,
    /// How loud at which power (0 to 100): the motors.
    power: Vec<(f64, f64)>,
    /// Its rate (Hz) at which speed.
    rate: Vec<(f64, f64)>,
}

/// What a `.sms` says, as far as a train that goes by needs it.
#[derive(Debug, Clone, PartialEq, Default)]
struct Sounds {
    loops: Vec<Loop>,
    horn: Option<(String, f64)>,
    opens: Option<(String, f64)>,
    closes: Option<(String, f64)>,
    air: Option<(String, f64)>,
    /// Its loops go by the turns of an engine.
    diesel: bool,
}

fn curve(of: &[Node], name: &str, by: &str) -> Vec<(f64, f64)> {
    let Some(c) = of.iter().filter_map(|n| n.named(name)).find(|c| c.iter().any(|n| matches!(n, Node::Word(w) if w.eq_ignore_ascii_case(by)))) else { return Vec::new() };
    let n = find(c, "CurvePoints").map(numbers).unwrap_or_default();
    // (the first says how many; only the way forward)
    let mut p: Vec<(f64, f64)> = n.get(1..).unwrap_or_default().chunks_exact(2).map(|p| (p[0], p[1])).filter(|p| p.0 >= 0.0).collect();
    p.sort_by(|a, b| a.0.total_cmp(&b.0));
    p.dedup_by(|a, b| a.0 == b.0);
    p
}

fn files(of: &[Node]) -> Vec<String> {
    of.iter().filter_map(|n| n.named("File")).filter_map(|f| f.iter().find_map(|n| match n { Node::Word(w) => Some(w.clone()), _ => None })).collect()
}

fn streams(of: &[Node], out: &mut Sounds, there: &dyn Fn(&str) -> bool) {
    for n in of {
        let Node::List(name, s) = n else { continue };
        if !name.eq_ignore_ascii_case("Stream") { streams(s, out, there); continue }
        // (one that was left open holds the ones after it)
        streams(s, out, there);
        let volume = find(s, "Volume").map(numbers).and_then(|v| v.first().copied()).unwrap_or(1.0);
        for t in find(s, "Triggers").unwrap_or_default() {
            let Node::List(kind, t) = t else { continue };
            if kind.eq_ignore_ascii_case("Discrete_Trigger") {
                let what = numbers(t).first().copied().unwrap_or(0.0) as i32;
                let file = ["PlayOneShot", "StartLoopRelease", "StartLoop"].iter().find_map(|k| find(t, k)).and_then(|f| files(f).into_iter().find(|f| there(f)));
                let Some(file) = file else { continue };
                let to = match what { 8 => &mut out.horn, 105 => &mut out.opens, 106 => &mut out.closes, 54 => &mut out.air, 10 if out.horn.is_none() => &mut out.horn, _ => continue };
                if to.is_none() { *to = Some((file, volume)) }
                continue;
            }
            let by_speed = kind.eq_ignore_ascii_case("Initial_Trigger") || t.iter().any(|n| matches!(n, Node::Word(w) if w.eq_ignore_ascii_case("Speed_Inc_Past")));
            let Some(file) = ["StartLoop", "StartLoopRelease"].iter().find_map(|k| find(t, k)).filter(|_| by_speed).and_then(|f| files(f).into_iter().find(|f| there(f))) else { continue };
            let kmh = |c: Vec<(f64, f64)>| c.into_iter().map(|p| (p.0 * 3.6, p.1)).collect::<Vec<_>>();
            let mut power = curve(s, "VolumeCurve", "Variable1Controlled");
            // (an engine's turns, from 0 to 1: its loops fade into one another)
            if power.is_empty() {
                power = curve(s, "VolumeCurve", "Variable2Controlled").into_iter().map(|p| (p.0 * 100.0, p.1)).collect();
                out.diesel |= !power.is_empty();
            }
            let l = Loop { file, volume, loud: kmh(curve(s, "VolumeCurve", "SpeedControlled")), power, rate: kmh(curve(s, "FrequencyCurve", "SpeedControlled")) };
            // (one that is as loud at a stand as under way is no sound of the running)
            if (!l.loud.is_empty() || !l.power.is_empty()) && !out.loops.iter().any(|x| x.file.eq_ignore_ascii_case(&l.file)) { out.loops.push(l) }
            break;
        }
    }
}

/// Every file under `dir`, a few folders down.
fn under(dir: &Path, deep: usize, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() { if deep > 0 { under(&p, deep - 1, out) } } else { out.push(p) }
    }
}

/// The sounds of the train in folder `from`, with the files they are in: those heard from
/// outside, of the `.sms` that says most.
fn look(from: &Path) -> Option<(Sounds, Vec<PathBuf>)> {
    let mut all = Vec::new();
    under(from, 4, &mut all);
    let is = |p: &Path, e: &str| p.extension().is_some_and(|x| x.eq_ignore_ascii_case(e));
    let waves: Vec<PathBuf> = all.iter().filter(|p| is(p, "wav")).cloned().collect();
    let there = |f: &str| wave(&waves, f).is_some();
    let worth = |s: &Sounds| s.loops.len() * 2 + s.loops.iter().filter(|l| !l.power.is_empty()).count() * 4 + [&s.horn, &s.opens, &s.closes, &s.air].iter().filter(|x| x.is_some()).count();
    let mut best = Sounds::default();
    for p in all.iter().filter(|p| is(p, "sms")) {
        let Ok(b) = std::fs::read(p) else { continue };
        let n = read(&text(&b));
        fn outside(of: &[Node]) -> bool { of.iter().any(|n| match n { Node::List(k, x) if k.eq_ignore_ascii_case("Activation") => find(x, "ExternalCam").is_some(), Node::List(_, x) => outside(x), _ => false }) }
        if !outside(&n) { continue }
        let mut s = Sounds::default();
        streams(&n, &mut s, &there);
        if worth(&s) > worth(&best) { best = s }
    }
    (worth(&best) > 0).then_some((best, waves))
}

fn wave(all: &[PathBuf], f: &str) -> Option<PathBuf> {
    let name = f.rsplit(['\\', '/']).next()?;
    all.iter().find(|p| p.file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(name))).cloned()
}

/// How many samples a second a wave has.
fn rate(p: &Path) -> Option<u32> {
    let b = std::fs::read(p).ok()?;
    let i = b.windows(4).position(|w| w == b"fmt ")?;
    Some(u32::from_le_bytes(b.get(i + 12..i + 16)?.try_into().ok()?)).filter(|r| (4000..200_000).contains(r))
}

/// Whether the trains of folder `cars` have sounds.
pub fn there(cars: &Path) -> bool {
    [FOLDER, DIESEL].iter().any(|f| cars.join(f).join(HEAD).is_file())
}

/// The folder a train's sounds are in: those taken from another one, else the program's.
pub fn folder(cars: &Path, diesel: bool) -> &'static str {
    let (taken, own) = if diesel { (DIESEL, OWN_DIESEL) } else { (FOLDER, OWN) };
    if cars.join(taken).join(HEAD).is_file() { taken } else { own }
}

/// What a car's file says more when they have: the one at the head sounds the horn.
pub fn block(folder: &str, head: bool) -> String {
    format!("[script]\r\n1\r\n{folder}\\toshiba.osc\r\n\r\n[varnamelist]\r\n1\r\n{folder}\\toshiba_varlist.txt\r\n\r\n[constfile]\r\n1\r\n{folder}\\toshiba_constfile.txt\r\n\r\n[sound_ai]\r\n{folder}\\{}\r\n\r\n", if head { HEAD } else { REST })
}

pub fn remove(cars: &Path) -> std::io::Result<()> {
    for f in [FOLDER, DIESEL] { if cars.join(f).is_dir() { std::fs::remove_dir_all(cars.join(f))? } }
    Ok(())
}

/// The sounds of the train in `from` given to the trains of folder `cars`: how many.
pub fn take(from: &Path, cars: &Path) -> anyhow::Result<usize> {
    let Some((s, waves)) = look(from) else { anyhow::bail!("{}", tr("There is no train's sound there: choose the folder Sound of a train of Open Rails or MSTS, with its .sms and .wav files", "There is no train's sound there: choose the folder Sound of a train of Open Rails or MSTS, with its .sms and .wav files")) };
    let to = cars.join(if s.diesel { DIESEL } else { FOLDER });
    if to.is_dir() { std::fs::remove_dir_all(&to)? }
    std::fs::create_dir_all(&to)?;
    let mut n = 0;
    let mut copy = |f: &str| -> anyhow::Result<(String, u32)> {
        let from = wave(&waves, f).ok_or_else(|| anyhow::anyhow!("{f}"))?;
        let name = from.file_name().unwrap_or_default().to_string_lossy().to_string();
        if !to.join(&name).exists() { std::fs::copy(&from, to.join(&name))?; n += 1 }
        Ok((name, rate(&from).unwrap_or(44100)))
    };
    let pnt = |p: &[(f64, f64)]| p.iter().map(|p| format!("[pnt]\r\n{:.2}\r\n{:.3}\r\n", p.0, p.1)).collect::<String>();
    let (mut cfg, mut vars, mut consts, mut pitch) = (String::new(), String::from("Velocity\r\nAI_Scheduled_AtStation\r\noa_n\r\noa_v\r\noa_a\r\noa_s\r\noa_t\r\noa_fuerza\r\noa_puertas\r\noa_espera\r\noa_paro\r\n"), String::new(), String::new());
    for (i, l) in s.loops.iter().enumerate() {
        let (file, own) = copy(&l.file)?;
        let rate = if l.rate.is_empty() { vec![(0.0, own as f64)] } else { l.rate.clone() };
        let _ = write!(vars, "oa_tono{i}\r\n");
        let _ = write!(consts, "[newcurve]\r\noa_tono{i}\r\n{}\r\n", pnt(&rate));
        let _ = write!(pitch, "\t(L.L.oa_n) (F.L.oa_tono{i}) (S.L.oa_tono{i})\r\n");
        // (the game's own pitch: the rate times the variable over the reference)
        let _ = write!(cfg, "[loopsound]\r\n{file}\r\n1000\r\noa_tono{i}\r\n1000\r\n{:.2}\r\n[3d]\r\n0\r\n0\r\n1\r\n14\r\n", l.volume.clamp(0.05, 1.5));
        if !l.loud.is_empty() { let _ = write!(cfg, "[volcurve]\r\noa_n\r\n{}", pnt(&l.loud)); }
        if !l.power.is_empty() {
            let _ = write!(cfg, "[volcurve]\r\noa_fuerza\r\n{}", pnt(&l.power));
            // (a motor that stands makes none; an engine goes on)
            if !s.diesel { let _ = write!(cfg, "[volcurve]\r\noa_n\r\n{}", pnt(&[(0.0, 0.0), (1.5, 1.0)])); }
        }
        cfg.push_str("\r\n");
    }
    let mut once = |x: &Option<(String, f64)>, trigger: &str, range: f64| -> anyhow::Result<String> {
        let Some((f, v)) = x else { return Ok(String::new()) };
        let (file, _) = copy(f)?;
        Ok(format!("[sound]\r\n{file}\r\n{:.2}\r\n[3d]\r\n0\r\n0\r\n1.5\r\n{range}\r\n[trigger]\r\n{trigger}\r\n\r\n", v.clamp(0.05, 1.5)))
    };
    let mut doors = once(&s.opens, "oa_abre", 8.0)? + &once(&s.closes, "oa_cierra", 8.0)?;
    // (a locomotive has no doors to hear: its coaches have those that come with the program)
    if s.diesel && doors.is_empty() {
        for (f, t) in [("Abre_puertas.wav", "oa_abre"), ("Cierra_puertas.wav", "oa_cierra")] {
            if std::fs::copy(cars.join(OWN).join(f), to.join(f)).is_ok() { let _ = write!(doors, "[sound]\r\n{f}\r\n0.90\r\n[3d]\r\n0\r\n0\r\n1.5\r\n8\r\n[trigger]\r\n{t}\r\n\r\n"); }
        }
    }
    let rest = if s.diesel { doors.clone() } else { String::new() };
    cfg += &doors;
    cfg += &once(&s.air, "oa_aire", 8.0)?;
    let horn = once(&s.horn, "oa_bocina", 40.0)?;
    std::fs::write(to.join("toshiba_varlist.txt"), vars)?;
    std::fs::write(to.join("toshiba_constfile.txt"), consts)?;
    std::fs::write(to.join("toshiba.osc"), SCRIPT.replace("@TONOS@", &pitch).replace('\r', "").replace('\n', "\r\n"))?;
    // (only the locomotive has the engine)
    std::fs::write(to.join(REST), if s.diesel { &rest } else { &cfg })?;
    std::fs::write(to.join(HEAD), cfg + &horn)?;
    Ok(n)
}

/// How fast it goes, how hard its motors pull (from how it gains speed), when it stops and
/// leaves, and its doors: the game waits at a station until the script says they are shut.
const SCRIPT: &str = "{init}
	0 (S.L.oa_puertas)
{end}

{frame_ai}
	(L.L.Velocity) abs (S.L.oa_n)
	(L.L.oa_n) (L.L.oa_v) - (L.S.Timegap) 0.001 max / 3.6 / (S.L.oa_a)
	(L.L.oa_n) (S.L.oa_v)
	(L.L.oa_a) (L.L.oa_s) - (L.S.Timegap) 2 * 1 min * (L.L.oa_s) + (S.L.oa_s)
	0 (S.L.oa_t)
	(L.L.oa_s) 0 > {if} 20 (S.L.oa_t) {endif}
	(L.L.oa_s) 0.06 > {if} 100 (S.L.oa_t) {endif}
	(L.L.oa_t) (L.L.oa_fuerza) - (L.S.Timegap) 1.5 * 1 min * (L.L.oa_fuerza) + (S.L.oa_fuerza)
@TONOS@
	(L.L.AI_Scheduled_AtStation) 0 > (L.L.oa_puertas) 0 = &&
	{if}
		1 (S.L.oa_puertas)
		(T.L.oa_abre)
	{endif}
	(L.L.AI_Scheduled_AtStation) 0 <
	{if}
		(L.L.oa_puertas) 1 =
		{if}
			0 (S.L.oa_puertas)
			2.5 (S.L.oa_espera)
			(T.L.oa_cierra)
		{endif}
		(L.L.oa_espera) (L.S.Timegap) - (S.L.oa_espera)
		(L.L.oa_espera) 0 <
		{if}
			0 (S.L.AI_Scheduled_AtStation)
		{endif}
	{endif}
	(L.L.oa_n) 1 < (L.L.oa_paro) 0 = &&
	{if}
		1 (S.L.oa_paro)
		(T.L.oa_aire)
	{endif}
	(L.L.oa_n) 5 > (L.L.oa_paro) 1 = &&
	{if}
		0 (S.L.oa_paro)
		(T.L.oa_bocina)
	{endif}
{end}
";

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A train's sounds as Open Rails has them, a bracket left open as in real ones.
    pub(crate) fn sample(d: &Path) -> PathBuf {
        let s = d.join("Sound");
        std::fs::create_dir_all(&s).unwrap();
        for (f, r) in [("motor.wav", 11025u32), ("rueda1.wav", 44100), ("bocina.wav", 44100), ("abre.wav", 44100), ("cierra.wav", 22050)] {
            let mut b = b"RIFF\x00\x00\x00\x00WAVEfmt \x10\x00\x00\x00\x01\x00\x01\x00".to_vec();
            b.extend(r.to_le_bytes());
            b.extend((r * 2).to_le_bytes());
            b.extend([2, 0, 16, 0]);
            b.extend(b"data");
            b.extend(2000u32.to_le_bytes());
            b.extend([0u8; 2000]);
            std::fs::write(s.join(f), b).unwrap();
        }
        let sms = r#"SIMISA@@@@@@@@@@JINX0x1t______
Tr_SMS ( ScalabiltyGroup( 5 Activation ( ExternalCam () Distance (500) ) Streams ( 5
 Stream ( Priority ( 6 ) Triggers ( 2 Skip ( ** a ** ) Initial_Trigger ( StartLoop ( 1 File ( "Motor.wav" -1 ) SelectionMethod ( SequentialSelection ) ) ) )
  FrequencyCurve( SpeedControlled CurvePoints ( 3 -33.3 25000 0.0 1000 33.3 25000 ) Granularity ( 100 ) )
  VolumeCurve( Variable1Controlled CurvePoints ( 2 0 0.0 100 1.0 ) ) )
 Stream ( Volume ( 0.6 ) Triggers ( 2 Variable_Trigger ( Speed_Inc_Past 0.1 StartLoop ( 1 File ( "rueda1.wav" -1 ) ) ) Variable_Trigger ( Speed_Dec_Past 0.1 ReleaseLoopRelease () ) )
  VolumeCurve( SpeedControlled CurvePoints ( 4 -10 1.0 0.0 0.0 10 1.0 20 0.5 ) )
 Stream ( Volume (2.3) Triggers ( 1 Discrete_Trigger ( 8 PlayOneShot ( 2 File ( "falta.wav" -1 ) File ( "bocina.wav" -1 ) ) ) ) )
 Stream ( Triggers ( 2 Discrete_Trigger ( 105 PlayOneShot ( 1 File ( "abre.wav" -1 ) ) ) Discrete_Trigger ( 106 PlayOneShot ( 1 File ( "cierra.wav" -1 ) ) ) ) )
) ) )"#;
        let mut b = vec![0xFF, 0xFE];
        b.extend(sms.encode_utf16().flat_map(u16::to_le_bytes));
        std::fs::write(s.join("tren.sms"), b).unwrap();
        d.to_path_buf()
    }

    #[test]
    fn a_train_of_open_rails_is_read() {
        let d = std::env::temp_dir().join(format!("oa-sms-{}", std::process::id()));
        let (s, _) = look(&sample(&d)).unwrap();
        println!("SMS {s:?}");
        assert_eq!(s.loops.iter().map(|l| l.file.to_lowercase()).collect::<std::collections::BTreeSet<_>>(), ["motor.wav".to_string(), "rueda1.wav".into()].into());
        let w = s.loops.iter().find(|l| l.file == "rueda1.wav").unwrap();
        assert_eq!((w.volume, w.loud.clone()), (0.6, vec![(0.0, 0.0), (36.0, 1.0), (72.0, 0.5)]));
        assert_eq!((s.horn, s.opens.map(|x| x.0), s.closes.map(|x| x.0)), (Some(("bocina.wav".into(), 2.3)), Some("abre.wav".into()), Some("cierra.wav".into())));
        assert!(look(&d.join("nada")).is_none());
        let _ = std::fs::remove_dir_all(d);
    }
}
