//! Compose typed stages inside the generated extension. The scalar functions
//! remain available for the independent audit and for non-pipeline callers.
use super::*;

pub(super) fn stages(config: &Value) -> impl Iterator<Item = &Value> {
    config
        .get("next")
        .into_iter()
        .chain(config["tail"].as_array().into_iter().flatten())
}

pub(super) fn module_name(index: usize) -> String {
    if index == 0 {
        "turbo_stage".into()
    } else {
        format!("turbo_stage_{index}")
    }
}

pub(super) fn generate(
    config: &Value,
    symbol: &str,
    params: &str,
    passed: &str,
    ret: &str,
) -> Option<String> {
    let mut call = format!("port::{symbol}(item{passed})");
    let mut ty = ret;
    let mut module = String::new();
    for (i, stage) in stages(config).enumerate() {
        let next = stage["symbol"].as_str()?;
        if i >= 7 || ty != "String" || !next.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            return None;
        }
        if stage["repeat"] == true {
            if next != symbol || stage["crate"] != config["crate"] {
                return None;
            }
            call.push_str(&format!(".and_then(|item| port::{symbol}(item{passed}))"));
            ty = ret;
        } else {
            let name = module_name(i);
            module.push_str(&format!("mod {name};\n"));
            call.push_str(&format!(".and_then({name}::{next})"));
            ty = if stage["string"] == true {
                "String"
            } else {
                "i64"
            };
        }
    }
    if let Some(add) = config["adapter"]["add"].as_i64() {
        if ret != "i64" {
            return None;
        }
        call.push_str(&format!(".map(|value| i128::from(value) + ({add}_i128))"));
        if let Some(empty) = config["adapter"]["empty"].as_i64() {
            call = format!("if item.is_empty() {{ Ok({empty}_i128) }} else {{ {call} }}");
        }
        ty = "i128";
    }
    let (seed, audit, reduce) = match config["reduction"].as_str() {
        Some("crc32") if ty == "String" => {
            let guard = if config["encoding"] == "ascii" {
                r#"if !value.is_ascii() {return Err(String::from("UnicodeEncodeError: non-ASCII pipeline result"));}"#
            } else {
                ""
            };
            (
                "seed",
                "audit",
                format!(
                    r#"
                let mut crc = crc32fast::Hasher::new_with_initial(seed);
                for value in &values {{
                    {guard}
                    crc.update(value.as_bytes());
                }}
                let state = i128::from(crc.finalize());
                Ok((if audit {{ values }} else {{ Vec::new() }}, state))
            "#
                ),
            )
        }
        Some("sum") if ty == "i64" || ty == "i128" => {
            // Up to 65536 signed widths (and one i64 adjustment) fit in i128.
            let op = if ty == "i64" { ".map(i128::from)" } else { "" };
            (
                "_seed",
                "audit",
                format!(
                    r#"
                let total = values.iter().copied(){op}.sum::<i128>();
                Ok((if audit {{ values }} else {{ Vec::new() }}, total))
            "#
                ),
            )
        }
        None => ("_seed", "_audit", "Ok((values, 0))".to_owned()),
        _ => return None,
    };
    let map = if passed.is_empty() && config["next"].is_null() && config["adapter"]["add"].is_null()
    {
        format!("port::{symbol}")
    } else {
        format!("|item| {call}")
    };
    Some(format!(
        r#"
{module}
#[pyfunction]
fn _turbo_pipeline(py: Python<'_>, inputs: Vec<String>, {seed}: u32, {audit}: bool{params}) -> PyResult<(Vec<{ty}>, i128)> {{
    use rayon::prelude::*;
    py.detach(move || -> Result<_,String> {{
        let values = inputs.into_par_iter().map({map})
            .collect::<Vec<_>>().into_iter().collect::<Result<Vec<_>,String>>()?;
        {reduce}
    }}).map_err(crate::error)
}}
"#
    ))
}

pub(super) fn prepare(dir: &Path, config: &Value) -> Result<()> {
    if config["reduction"] == "crc32" {
        let file = dir.join("Cargo.toml");
        let manifest = fs::read_to_string(&file)?;
        ensure!(
            manifest.contains("[dependencies]"),
            "missing generated dependencies"
        );
        if !manifest.lines().any(|l| l.starts_with("crc32fast =")) {
            fs::write(
                file,
                manifest.replacen("[dependencies]", "[dependencies]\ncrc32fast = \"1.5\"", 1),
            )?;
        }
    }
    for (i, stage) in stages(config).enumerate() {
        if stage["repeat"] == true {
            continue;
        }
        let symbol = stage["symbol"]
            .as_str()
            .context("missing downstream symbol")?;
        let src = Path::new(
            stage["crate"]
                .as_str()
                .context("missing downstream crate")?,
        );
        ensure!(
            relative(src) && src.starts_with("rust") && src.components().count() == 2,
            "invalid downstream crate"
        );
        let path = dir
            .parent()
            .context("missing parent")?
            .join(src.file_name().context("missing crate")?);
        let code = fs::read_to_string(path.join("src/port.rs"))?;
        let compact: String = code.split_whitespace().collect();
        let sig = format!("pubfn{symbol}(");
        let ty = if stage["string"] == true {
            "String"
        } else {
            "i64"
        };
        let end = format!(":String)->Result<{ty},String>{{");
        let arg = compact
            .split_once(&sig)
            .and_then(|(_, s)| s.split_once(&end))
            .context("expected a unary String port with matching output type")?
            .0;
        ensure!(
            arg.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'),
            "unsupported downstream arguments"
        );
        let dest = dir.join(format!("src/{}.rs", module_name(i)));
        ensure!(!dest.exists(), "downstream module already present");
        fs::write(dest, code)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compose_ordered_string_stages_before_integer_reduction() {
        let mut spec = json!({"next":{"symbol":"clean","string":true},
            "tail":[{"symbol":"width"}],"reduction":"sum"});
        let render = |config: &Value| generate(config, "encode", "", "", "String");
        let generated = render(&spec).unwrap();
        assert!(generated.contains(
            "port::encode(item).and_then(turbo_stage::clean).and_then(turbo_stage_1::width)"
        ));
        assert!(generated.contains("sum::<i128>()"));
        spec["next"]["string"] = json!(false);
        assert!(render(&spec).is_none());
        spec["next"] = json!({"symbol":"encode","repeat":true,"crate":"rust/encode"});
        spec["crate"] = json!("rust/encode");
        let repeated = generate(&spec, "encode", ", flag: bool", ",flag", "String").unwrap();
        assert!(repeated.contains("and_then(|item| port::encode(item,flag))"));
        spec["next"]["symbol"] = json!("other");
        assert!(render(&spec).is_none());
    }
}
