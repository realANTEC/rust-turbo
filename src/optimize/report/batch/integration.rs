//! Run the native builders even on machines where noisy timing vetoes scalar selection.
//! Work only on disposable copies. These checks never publish a cache or a selection.
use super::*;

#[test]
#[ignore = "requires TURBO_LINKS_RUN, Rust Anything and a Rust toolchain"]
fn real_advanced_bindings() -> Result<()> {
    let saved = PathBuf::from(std::env::var_os("TURBO_LINKS_RUN").context("set TURBO_LINKS_RUN")?);
    let (root, _, run) = load(&saved)?;
    let scalar = Checkpoint::read(&run.checkpoint(&root)?)?;
    let baseline = Checkpoint::read(&root.join("baseline"))?;
    let dir = std::env::current_dir()?.join("target").join(format!(
        "bindings-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_millis()
    ));
    fs::create_dir(&dir)?;
    let mut ports = json!({});
    for p in run.retained_ports()? {
        ports[&p.pick.function] = json!(Path::new("rust").join(p.crate_dir.file_name().unwrap()));
    }
    let options = Options {
        path: saved,
        out: dir.clone(),
        cache: None,
        cache_only: false,
        size: Size::Fixed(64),
        standard: false,
        function: None,
        timeout: 60,
        engine_timeout: 900,
        json: false,
        test: run.test.iter().map(OsString::from).collect(),
        command: vec![run.command[0].clone().into(), "job.py".into()],
    };
    for (name, source, steps) in [
        (
            "multi",
            r#"import mdurl
from xlsxwriter.utility import xl_pixel_width
labels = ['Tokyo', '東京', 'São Paulo', ''] * 67
urls = [mdurl.encode(u) for u in labels]
widths = [xl_pixel_width(s) for s in labels]
links = [xl_pixel_width(s) for s in urls]
print(sum(widths), sum(links), len(urls))
"#,
            vec![("xl_pixel_width", 2), ("encode", 1)],
        ),
        (
            "deep",
            r#"import mdurl
from xlsxwriter.utility import xl_pixel_width
total = 7
for i in range(267):
    url = f'https://example.org/東京/{i}/São Paulo'
    total += xl_pixel_width(mdurl.encode(mdurl.encode(url)))
print(total)
"#,
            vec![("encode", 1)],
        ),
    ] {
        let base = dir.join(format!("{name}-python"));
        let mut current = dir.join(format!("{name}-scalar"));
        baseline.copy_to(&base)?;
        scalar.copy_to(&current)?;
        for path in [&base, &current] {
            fs::write(path.join("job.py"), source)?;
        }
        let mut previous: Vec<Evidence> = vec![];
        for (i, (symbol, sites)) in steps.into_iter().enumerate() {
            let step = i as u32 + 1;
            let pipeline = name == "deep";
            let trial = dir.join(format!("{name}-{step}"));
            Checkpoint::read(&current)?.copy_to(&trial)?;
            let attempt = run
                .attempts
                .iter()
                .find(|a| a.retained() && a.candidate.name == symbol)
                .context("expected both retained ports")?;
            let mut b = Evidence::new(root.clone(), step, pipeline, false, options.size);
            b.symbol = symbol.into();
            b.function = symbol.into();
            let cfg = options.evaluate(
                (&trial, &current, &base),
                Path::new(ports[symbol].as_str().unwrap()),
                attempt,
                &mut b,
                pipeline.then_some(&ports),
                true,
            )?;
            ensure!(
                cfg.is_some() && b.gate_passed && b.replayed > 0 && b.lines.len() == sites,
                "{}",
                b.summary()
            );
            assert_eq!(b.items, if pipeline { 267 } else { 268 * sites as u64 });
            if pipeline {
                assert_eq!(b.stages, ["encode", "encode", "xl_pixel_width", "sum"]);
            }
            eprintln!(
                "{name} pass {step} verified {} items in {} chunks and {} recorded cases",
                b.items, b.calls, b.replayed
            );
            previous.push(b);
            for evidence in &previous {
                evidence.check_counts(&trial, &options.command, Duration::from_secs(60))?;
            }
            let output = |folder: &Path| -> Result<Vec<u8>> {
                let result = Command::new(&options.command[0])
                    .args(["-B", "job.py"])
                    .current_dir(folder)
                    .output()?;
                ensure!(result.status.success(), "driver failed");
                Ok(result.stdout)
            };
            assert_eq!(output(&trial)?, output(&base)?);
            current = trial;
        }
    }
    Ok(())
}
