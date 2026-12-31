//! Add a consuming, one-shot PyO3 entry point in the disposable generated crate.
//! Only recognize Rust Anything 6.5's default string index. Custom indexes and
//! unfamiliar signatures continue using the engine's original batch class.
use super::*;

fn binding(source: &str, symbol: &str, class: &str, config: &Value) -> Option<String> {
    let bytes = config["utf8"] == true;
    let index = format!("{}DefaultIndex", class.strip_suffix("Batch")?);
    let compact: String = source.split_whitespace().collect();
    let marker = format!("m.add_class::<crate::{class}>()?;");
    if !source.contains(&marker)
        || !compact.contains(&format!("pubstruct{index}{{items:Vec<String>,}}"))
        || compact.contains("_turbo_owned")
    {
        return None;
    }
    let body = compact
        .split_once(&format!("impl{index}{{"))?
        .1
        .split_once("pubfnrun(&self")?
        .1;
    let (args, body) = body.split_once(")->Result<Vec<")?;
    let (ret, body) = body.split_once(">,String>{")?;
    if !matches!(ret, "i64" | "f64" | "bool" | "String") || (bytes && ret != "String") {
        return None;
    }
    let mut params = String::new();
    let mut passed = String::new();
    for arg in args.split(',').filter(|a| !a.is_empty()) {
        let (name, ty) = arg.split_once(':')?;
        if !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            || matches!(name, "inputs" | "item" | "py")
            || (config["pipeline"] == true && matches!(name, "seed" | "audit" | "_seed" | "_audit"))
        {
            return None;
        }
        let suffix = match ty {
            "bool" | "i64" | "f64" => "",
            "Option<String>" | "String" => ".clone()",
            _ => return None,
        };
        params.push_str(&format!(", {name}: {ty}"));
        passed.push_str(&format!(",{name}{suffix}"));
    }
    let expected = format!(
        "userayon::prelude::*;self.items.par_iter().map(|item|port::{symbol}(item.clone(){passed})).collect::<Vec<_>>().into_iter().collect()}}}}"
    );
    if !body.starts_with(&expected) {
        return None;
    }
    if config["pipeline"] == true {
        let generated = pipeline::generate(config, symbol, &params, &passed, ret)?;
        let module = source.replacen(
            &marker,
            &format!(
                "m.add_function(wrap_pyfunction!(crate::_turbo_pipeline, m)?)?;\n    {marker}"
            ),
            1,
        );
        return Some(format!("{module}\n{generated}"));
    }
    let (output, finish) = if bytes {
        (
            "Py<pyo3::types::PyBytes>",
            "values.into_iter().map(|s| pyo3::types::PyBytes::new(py, s.as_bytes()).unbind()).collect()",
        )
    } else {
        (ret, "values")
    };
    let operation = if passed.is_empty() {
        format!("port::{symbol}")
    } else {
        format!("|item| port::{symbol}(item{passed})")
    };
    let module = source.replacen(
        &marker,
        &format!("m.add_function(wrap_pyfunction!(crate::_turbo_owned, m)?)?;\n    {marker}"),
        1,
    );
    Some(format!(
        r#"{module}
#[pyfunction]
fn _turbo_owned(py: Python<'_>, inputs: Vec<String>{params}) -> PyResult<Vec<{output}>> {{
    use rayon::prelude::*;
    let values = py.detach(move || {{
        inputs.into_par_iter().map({operation})
            .collect::<Vec<_>>().into_iter().collect::<Result<Vec<_>, String>>()
    }}).map_err(crate::error)?;
    Ok({finish})
}}
"#
    ))
}

pub(super) fn install(dir: &Path, symbol: &str, config: &Value) -> Result<bool> {
    let path = dir.join("src/lib.rs");
    let source = fs::read_to_string(&path)?;
    let class = config["batch_class"]
        .as_str()
        .context("missing batch class")?;
    let Some(code) = binding(&source, symbol, class, config) else {
        return Ok(false);
    };
    if config["pipeline"] == true {
        pipeline::prepare(dir, config)?;
    }
    fs::write(&path, code)?;
    let mut fmt = Command::new("rustfmt");
    fmt.args(["--edition", "2024", "--config", "skip_children=true"])
        .arg(&path);
    let status = runner::tool(fmt, dir, Duration::from_secs(60), None)?.status;
    ensure!(status.success(), "could not format generated binding");
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    const INDEX: &str = r#"
pub struct ScoreDefaultIndex { items: Vec<String>, }
impl ScoreDefaultIndex {
    pub fn run(&self, escape: bool) -> Result<Vec<String>, String> {
        use rayon::prelude::*;
        self.items.par_iter()
            .map(|item| port::score(item.clone(), escape))
            .collect::<Vec<_>>().into_iter().collect()
    }
}
m.add_class::<crate::ScoreBatch>()?;"#;

    #[test]
    fn consume_only_the_exact_default_index() {
        let patch = binding(INDEX, "score", "ScoreBatch", &json!({"utf8":true})).unwrap();
        assert!(patch.contains("port::score(item,escape)"));
        assert!(patch.contains("PyBytes::new"));
        assert_eq!(patch.matches("item.clone()").count(), 1);
        assert!(binding(INDEX, "other", "ScoreBatch", &Value::Null).is_none());
        for source in [
            INDEX.replace("DefaultIndex", "CustomIndex"),
            INDEX.replace("bool", "Custom"),
            INDEX.replace("item.clone()", "item.trim().into()"),
            INDEX.replace("par_iter", "iter"),
        ] {
            assert!(binding(&source, "score", "ScoreBatch", &Value::Null).is_none());
        }
    }
}
