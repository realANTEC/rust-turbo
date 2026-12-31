use super::*;

fn profile(rows: &[(&str, &str, f64)]) -> Assessment {
    let mut p = Assessment::default();
    p.profile.total_ms = 1000.;
    for &(name, class, direct) in rows {
        let file = PathBuf::from(format!("{name}.py"));
        p.candidates.push(Candidate {
            name: name.into(),
            class: class.into(),
            file: file.clone(),
            line: 5,
            share: 80.,
            ceiling: 5.,
            ..Default::default()
        });
        p.profile.hot.push(Frame {
            file,
            line: 5,
            name: name.into(),
            self_ms: direct * 10.,
            calls: Some(20),
            exported: true,
            portable: true,
            total_pct: 80.,
            ..Default::default()
        });
    }
    p
}

fn run(p: &mut Assessment, selection: Selection, repeat: Option<Assessment>) {
    p.rank(
        &selection,
        Path::new("entry.py"),
        |c| c.name != "used",
        || Ok(Some(repeat.expect("redundant profile"))),
    )
    .unwrap();
}

#[test]
fn ranks_recommended_first_then_experiments_by_conservative_direct_share() {
    let mut p = profile(&[
        ("wrapper", "experimental", 1.),
        ("variable", "experimental", 30.),
        ("stable", "experimental", 25.),
        ("ready", "recommended", 12.),
    ]);
    let second = profile(&[
        ("variable", "experimental", 21.),
        ("stable", "experimental", 26.),
    ]);
    run(&mut p, Selection::default(), Some(second));
    assert_eq!(p.next(|_| true).unwrap().name, "ready");
    assert_eq!(p.next(|c| c.name != "ready").unwrap().name, "stable");
    assert_eq!(p.candidates[2].review.rank, Some(3));
    assert_eq!(p.candidates[3].review.rank, None);
    assert_eq!(p.candidates[1].review.samples.len(), 2);
    let saved = serde_json::to_vec(&p).unwrap();
    let loaded: Assessment = serde_json::from_slice(&saved).unwrap();
    assert_eq!(loaded.candidates[1].review.rank, Some(2));
}

#[test]
fn excludes_duplicate_names_entry_prior_attempts_and_unsupported_classes() {
    let mut p = profile(&[
        ("entry", "recommended", 40.),
        ("used", "experimental", 40.),
        ("same", "recommended", 40.),
        ("same", "experimental", 40.),
        ("bad", "unsuitable", 40.),
        ("other", "not-measured", 40.),
    ]);
    p.candidates[3].file = "elsewhere.py".into();
    run(&mut p, Selection::default(), None);
    assert!(p.next(|_| true).is_none());
}

#[test]
fn named_and_recommended_only_modes_never_expand_the_search() {
    let mut p = profile(&[("hot", "experimental", 40.), ("ok", "recommended", 30.)]);
    let mut selection = Selection {
        discovery: Mode::RecommendedOnly,
        ..Default::default()
    };
    run(&mut p, selection, None);
    assert_eq!(p.next(|_| true).unwrap().name, "ok");
    assert!(p.next(|c| c.name == "hot").is_none());
    selection = Selection {
        function: Some("hot".into()),
        ..Default::default()
    };
    run(&mut p, selection, None);
    assert!(p.next(|_| true).is_none());
    run(
        &mut p,
        Selection {
            function: Some("hot".into()),
            allow_experimental: true,
            ..Default::default()
        },
        None,
    );
    assert_eq!(p.next(|_| true).unwrap().name, "hot");
}

#[test]
fn weak_or_missing_evidence_never_schedules_a_second_run() {
    for case in 0..6 {
        let mut p = profile(&[("maybe", "experimental", 15.)]);
        match case {
            0 => p.profile.total_ms = 299.,
            1 => p.candidates[0].ceiling = 1.05,
            2 => p.profile.hot[0].calls = Some(19),
            3 => p.profile.hot[0].self_ms = 99.,
            4 => p.profile.hot[0].calls = None,
            _ => p.profile.hot.clear(),
        }
        run(&mut p, Selection::default(), None);
        assert!(p.next(|_| true).is_none());
    }
}

#[test]
fn requires_matching_stable_confirmation_and_respects_time_limit() {
    let initial = || profile(&[("hot", "experimental", 30.)]);
    for case in 0..7 {
        let mut second = initial();
        match case {
            0 => second.candidates[0].line += 1,
            1 => second.candidates[0].file = "moved.py".into(),
            2 => second.candidates[0].class = "unsuitable".into(),
            3 => second.profile.hot[0].self_ms = 150.,
            4 => second.profile.hot[0].calls = Some(10),
            5 => second.candidates.push(second.candidates[0].clone()),
            _ => second.candidates.clear(),
        }
        let mut p = initial();
        run(&mut p, Selection::default(), Some(second));
        assert!(p.next(|_| true).is_none());
    }
    let mut p = initial();
    p.rank(
        &Selection::default(),
        Path::new("entry.py"),
        |_| true,
        || Ok(None),
    )
    .unwrap();
    assert!(p.next(|_| true).is_none());
    assert!(p.candidates[0].review.reason.contains("budget"));
}
