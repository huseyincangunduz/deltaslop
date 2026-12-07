use super::*;
use crate::parser::parse_file;

fn vm(src: &str) -> Vm {
    let mut p = Program::default();
    parse_file(&mut p, "t.story", src).unwrap();
    Vm::new(p, vec!["neutral".into(), "happy".into(), "sad".into()])
}

fn state() -> GameState {
    let mut s = GameState::default();
    s.join("ada");
    s.join("bora");
    s
}

/// Plays the engine: answers every waiting command right away (menus get
/// the next entry of `choices`) and runs until nothing is left to do.
/// Returns every command produced, `MainFinished` included.
fn drive(vm: &mut Vm, state: &mut GameState, choices: &[usize]) -> Vec<Command> {
    let mut choices = choices.iter().copied();
    let mut seen = Vec::new();
    for _ in 0..1000 {
        let reqs = vm.update(state, 0.1);
        for r in reqs {
            match &r.command {
                Command::Menu(_) => vm.reply(r.thread, Reply::Choice(choices.next().unwrap_or(0))),
                c if c.waits() => vm.reply(r.thread, Reply::Done),
                _ => {}
            }
            seen.push(r.command);
        }
        if !vm.main_busy() && vm.threads.is_empty() {
            break;
        }
    }
    seen
}

fn run(src: &str, state: &mut GameState, choices: &[usize]) -> Vec<Command> {
    let mut vm = vm(src);
    vm.queue_main("a", None);
    drive(&mut vm, state, choices)
}

fn say(text: &str) -> Command {
    Command::Say {
        speaker: "ada".into(),
        text: text.into(),
        line_id: None,
    }
}

fn says(cmds: &[Command]) -> Vec<String> {
    cmds.iter()
        .filter_map(|c| match c {
            Command::Say { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn say_waits_for_the_engine() {
    let mut v = vm("label a:\n    ada \"bir\"\n    ada \"iki\"\n");
    let mut s = state();
    v.queue_main("a", None);
    let r = v.update(&mut s, 0.016);
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].command, say("bir"));
    // Not answered yet: nothing new.
    assert!(v.update(&mut s, 0.016).is_empty());
    v.reply(r[0].thread, Reply::Done);
    let r = v.update(&mut s, 0.016);
    assert_eq!(r[0].command, say("iki"));
    v.reply(r[0].thread, Reply::Done);
    let r = v.update(&mut s, 0.016);
    assert_eq!(r[0].command, Command::MainFinished);
    assert!(!v.main_busy());
}

#[test]
fn line_id_is_passed_on() {
    let cmds = run("label a:\n    ada \"x\" #line:k1\n", &mut state(), &[]);
    assert_eq!(
        cmds[0],
        Command::Say {
            speaker: "ada".into(),
            text: "x".into(),
            line_id: Some("k1".into())
        }
    );
}

#[test]
fn jump_call_return_end() {
    let src = "label a:\n    call b\n    ada \"3\"\n    jump c\n    ada \"yok\"\n\
               label b:\n    ada \"1\"\n    call d\n    return\n    ada \"yok\"\n\
               label c:\n    ada \"4\"\n    end\n    ada \"yok\"\n\
               label d:\n    ada \"2\"\n";
    assert_eq!(says(&run(src, &mut state(), &[])), ["1", "2", "3", "4"]);
}

#[test]
fn if_elif_else() {
    let src = "label a:\n    if flags.n == 1:\n        ada \"bir\"\n    elif flags.n == 2:\n        ada \"iki\"\n    else:\n        ada \"diğer\"\n    ada \"son\"\n";
    for (n, want) in [(1, "bir"), (2, "iki"), (3, "diğer")] {
        let mut s = state();
        s.flags.insert("n".into(), Value::Int(n));
        assert_eq!(says(&run(src, &mut s, &[])), [want, "son"]);
    }
}

#[test]
fn menu_runs_the_chosen_block() {
    let src = "label a:\n    menu:\n        \"A\":\n            ada \"a\"\n        \"B {var:flags.x}\":\n            ada \"b\"\n    ada \"son\"\n";
    let mut s = state();
    s.flags.insert("x".into(), Value::Int(7));
    let cmds = run(src, &mut s, &[1]);
    assert_eq!(
        cmds[0],
        Command::Menu(vec![
            MenuChoice {
                text: "A".into(),
                line_id: None
            },
            MenuChoice {
                text: "B 7".into(),
                line_id: None
            },
        ])
    );
    assert_eq!(says(&cmds), ["b", "son"]);
}

#[test]
fn wait_pauses_for_time() {
    let mut v = vm("label a:\n    wait 0.5\n    ada \"x\"\n");
    let mut s = state();
    v.queue_main("a", None);
    // The wait starts on this frame and counts from the next one.
    assert!(v.update(&mut s, 0.016).is_empty());
    assert!(v.update(&mut s, 0.3).is_empty());
    assert!(v.update(&mut s, 0.3).iter().any(|r| r.command == say("x")));
}

#[test]
fn set_flags_and_interpolate() {
    let mut s = state();
    let cmds = run("label a:\n    set flags.isim = \"Ada\"\n    set flags.n = flags.n + 2\n    ada \"Selam {var:flags.isim}, {var:flags.n}\"\n", &mut s, &[]);
    assert_eq!(says(&cmds), ["Selam Ada, 2"]);
    assert_eq!(s.flags["n"], Value::Int(2));
}

#[test]
fn room_state_needs_an_object() {
    let src = "label a:\n    if room.picked:\n        ada \"boş\"\n    else:\n        give money 250\n        set room.picked = true\n        ada \"para\"\n";
    let mut s = state();
    let obj = ObjectRef {
        room: "ev".into(),
        object: "kanepe".into(),
    };
    for want in ["para", "boş"] {
        let mut v = vm(src);
        v.queue_main("a", Some(obj.clone()));
        assert_eq!(says(&drive(&mut v, &mut s, &[])), [want]);
    }
    assert_eq!(s.wallet, 250);

    // Without an object: error, the script stops, the game goes on.
    let cmds = run(src, &mut state(), &[]);
    assert_eq!(cmds, [Command::MainFinished]);
}

#[test]
fn emotion_and_party_commands() {
    let mut s = state();
    run(
        "label a:\n    emotion ada sad\n    join cem\n    leader cem\n    leave bora\n    outfit ada pajama\n    join cem\n    leave yok\n",
        &mut s,
        &[],
    );
    assert_eq!(s.members["ada"].emotion, "sad");
    assert_eq!(s.members["ada"].outfit, "pajama");
    assert_eq!(s.party, ["cem", "ada"]);
}

#[test]
fn party_cannot_become_empty() {
    let mut s = GameState::default();
    s.join("ada");
    run("label a:\n    leave ada\n", &mut s, &[]);
    assert_eq!(s.party, ["ada"]);
}

#[test]
fn items_and_money() {
    let mut s = state();
    run(
        "label a:\n    give item elma 3\n    take item elma\n    give money 100\n    take money 30\n    take money 500\n",
        &mut s,
        &[],
    );
    assert_eq!(s.item_count("elma"), 2);
    assert_eq!(s.wallet, 0);
}

#[test]
fn engine_commands_in_order() {
    // Outside `novel:` an unqualified `show` means a portrait.
    let src = "label a:\n    show ada happy\n    teleport ev kapi_ici\n    move ada right 2\n    move deniz to 3 4\n    face ada up\n    fade out 1.0\n    fade in\n    lock_input\n    unlock_input\n    hide ada\n";
    let cmds = run(src, &mut state(), &[]);
    assert_eq!(
        cmds,
        [
            Command::Show {
                who: "ada".into(),
                kind: ShowKind::Portrait,
                emotion: "happy".into()
            },
            Command::Teleport {
                room: "ev".into(),
                spawn: "kapi_ici".into()
            },
            Command::Move {
                who: "ada".into(),
                target: MoveTarget::Steps(Dir::Right, 2)
            },
            Command::Move {
                who: "deniz".into(),
                target: MoveTarget::Tile(3, 4)
            },
            Command::Face {
                who: "ada".into(),
                dir: Dir::Up
            },
            Command::Fade {
                out: true,
                secs: 1.0
            },
            Command::Fade {
                out: false,
                secs: 0.5
            },
            Command::LockInput(true),
            Command::LockInput(false),
            Command::Hide("ada".into()),
            Command::MainFinished,
        ]
    );
}

#[test]
fn move_and_fade_wait_for_the_engine() {
    let mut v = vm("label a:\n    move ada up\n    ada \"x\"\n");
    let mut s = state();
    v.queue_main("a", None);
    let r = v.update(&mut s, 0.016);
    assert_eq!(r.len(), 1);
    assert!(v.update(&mut s, 0.016).is_empty());
    v.reply(r[0].thread, Reply::Done);
    assert_eq!(v.update(&mut s, 0.016)[0].command, say("x"));
}

#[test]
fn main_channel_queues() {
    let mut v = vm("label a:\n    ada \"a\"\nlabel b:\n    ada \"b\"\n");
    let mut s = state();
    v.queue_main("a", None);
    v.queue_main("b", None);
    v.queue_main("yok", None); // unknown: ignored
    assert_eq!(says(&drive(&mut v, &mut s, &[])), ["a", "b"]);
}

#[test]
fn ambient_runs_in_parallel_and_rejects_blocking_commands() {
    let src = "label a:\n    ada \"ana\"\n\
               label kus:\n    ada \"yasak\"\n    menu:\n        \"x\":\n            end\n    face deniz left\n    wait 1\n    jump kus\n";
    let mut v = vm(src);
    let mut s = state();
    v.start_ambient("kus", None);
    v.queue_main("a", None);
    let r = v.update(&mut s, 0.016);
    let cmds: Vec<_> = r.iter().map(|r| r.command.clone()).collect();
    // Ambient's say and menu are skipped, its face goes through; main says.
    assert!(cmds.contains(&Command::Face {
        who: "deniz".into(),
        dir: Dir::Left
    }));
    assert!(cmds.contains(&say("ana")));
    assert_eq!(says(&cmds), ["ana"]);
    // The ambient loop keeps going after its wait.
    let r = v.update(&mut s, 1.1);
    assert!(r.iter().any(|r| matches!(r.command, Command::Face { .. })));
    v.stop_ambient("kus");
    assert!(v
        .update(&mut s, 5.0)
        .iter()
        .all(|r| !matches!(r.command, Command::Face { .. })));
}

#[test]
fn ambient_start_stop_from_script() {
    let src = "label a:\n    ambient start kus\n\
               label kus:\n    face deniz up\n    wait 1\n    jump kus\n\
               label dur:\n    ambient stop kus\n";
    let mut v = vm(src);
    let mut s = state();
    v.queue_main("a", None);
    v.update(&mut s, 0.016); // a runs, starts kus
    assert!(v
        .update(&mut s, 0.016)
        .iter()
        .any(|r| matches!(r.command, Command::Face { .. })));
    v.queue_main("dur", None);
    v.update(&mut s, 0.016);
    assert!(v
        .update(&mut s, 5.0)
        .iter()
        .all(|r| !matches!(r.command, Command::Face { .. })));
}

#[test]
fn stop_all_ambient() {
    let mut v = vm("label kus:\n    face deniz up\n    wait 1\n    jump kus\n");
    let mut s = state();
    v.start_ambient("kus", None);
    v.update(&mut s, 0.016);
    v.stop_all_ambient();
    assert!(v.update(&mut s, 5.0).is_empty());
}

#[test]
fn endless_loop_is_stopped() {
    let mut v = vm("label a:\n    jump a\n");
    let mut s = state();
    v.queue_main("a", None);
    let r = v.update(&mut s, 0.016);
    assert_eq!(r.last().unwrap().command, Command::MainFinished);
}

#[test]
fn runtime_error_stops_only_that_script() {
    let src = "label a:\n    ada \"önce\"\n    set flags.x = 1 / 0\n    ada \"sonra\"\nlabel b:\n    ada \"b\"\n";
    let mut v = vm(src);
    let mut s = state();
    v.queue_main("a", None);
    v.queue_main("b", None);
    assert_eq!(says(&drive(&mut v, &mut s, &[])), ["önce", "b"]);
}

#[test]
fn later_milestone_commands_are_skipped() {
    let src = "label a:\n    camera shake\n    credits\n    ada \"son\"\n";
    let cmds = run(src, &mut state(), &[]);
    assert_eq!(says(&cmds), ["son"]);
}

#[test]
fn reload_stops_everything() {
    let mut v = vm("label a:\n    ada \"x\"\n");
    let mut s = state();
    v.queue_main("a", None);
    v.update(&mut s, 0.016);
    assert!(v.main_busy());
    v.set_program(Program::default());
    assert!(!v.main_busy());
}

#[test]
fn save_point_waits_for_the_save_menu() {
    let mut v = vm("label a:\n    save_point\n    ada \"sonra\"\n");
    let mut s = state();
    v.queue_main("a", None);
    let r = v.update(&mut s, 0.016);
    assert_eq!(r[0].command, Command::SaveMenu);
    assert!(v.update(&mut s, 0.016).is_empty());
    v.reply(r[0].thread, Reply::Done);
    assert_eq!(v.update(&mut s, 0.016)[0].command, say("sonra"));
}

#[test]
fn save_point_is_not_allowed_on_the_ambient_channel() {
    let mut v = vm("label a:\n    save_point\n    autosave\n");
    let mut s = state();
    v.start_ambient("a", None);
    let cmds: Vec<Command> = v
        .update(&mut s, 0.016)
        .into_iter()
        .map(|r| r.command)
        .collect();
    assert_eq!(cmds, [Command::Autosave]);
}

#[test]
fn save_mode_and_autosave() {
    let mut s = state();
    let cmds = run(
        "label a:\n    save_mode points_only\n    autosave\n",
        &mut s,
        &[],
    );
    assert_eq!(s.save_policy, SavePolicy::PointsOnly);
    assert_eq!(cmds, [Command::Autosave, Command::MainFinished]);
    run("label a:\n    save_mode disabled\n", &mut s, &[]);
    assert_eq!(s.save_policy, SavePolicy::Disabled);
}

#[test]
fn heal_and_give_exp() {
    let mut s = state();
    s.member_mut("ada").hp = 1;
    s.member_mut("bora").hp = 0;
    let src = "label a:\n    give exp 10\n    give exp 3 bora\n    heal ada\n    ada \"{var:party.ada.exp} {var:party.bora.exp} {var:party.bora.down}\"\n    heal party\n    ada \"{var:party.bora.down}\"\n";
    let cmds = run(src, &mut s, &[]);
    // bora was down for the shared EXP, so ada got all 10.
    assert_eq!(says(&cmds), ["10 3 true", "false"]);
    assert_eq!(s.members["ada"].hp, s.members["ada"].max_hp);
}

#[test]
fn lines_are_translated_by_line_id() {
    let src = "label a:\n    ada \"Merhaba {var:money}\"  #line:t_1\n    ada \"Etiketsiz\"\n    ada \"Boş\"  #line:t_3\n    menu:\n        \"Evet\":  #line:t_2\n            end\n";
    let mut v = vm(src);
    let mut s = state();
    s.wallet = 5;
    let table: HashMap<String, String> =
        [("t_1", "Hello {var:money}"), ("t_2", "Yes"), ("t_3", "")]
            .into_iter()
            .map(|(k, t)| (k.to_string(), t.to_string()))
            .collect();
    v.set_translations(Some(table));
    v.queue_main("a", None);
    let cmds = drive(&mut v, &mut s, &[0]);
    // Untagged and empty translations fall back to the source text.
    assert_eq!(says(&cmds), ["Hello 5", "Etiketsiz", "Boş"]);
    let menu = cmds.iter().find_map(|c| match c {
        Command::Menu(m) => Some(m[0].text.clone()),
        _ => None,
    });
    assert_eq!(menu.as_deref(), Some("Yes"));

    // Back to the source language.
    v.set_translations(None);
    v.queue_main("a", None);
    assert_eq!(says(&drive(&mut v, &mut s, &[0]))[0], "Merhaba 5");
}

#[test]
fn audio_commands_do_not_wait() {
    let src = "label a:\n    music bahce\n    sfx kapi\n    stop music 1.5\n    stop music\n    ada \"son\"\n";
    let mut v = vm(src);
    let mut s = state();
    v.queue_main("a", None);
    let cmds: Vec<Command> = v
        .update(&mut s, 0.016)
        .into_iter()
        .map(|r| r.command)
        .collect();
    assert_eq!(
        cmds,
        [
            Command::Music("bahce".into()),
            Command::Sfx("kapi".into()),
            Command::StopMusic(1.5),
            Command::StopMusic(0.0),
            say("son"),
        ]
    );
    // Also fine on the ambient channel.
    let mut v = vm("label a:\n    sfx kus\n");
    v.start_ambient("a", None);
    assert_eq!(
        v.update(&mut s, 0.016)[0].command,
        Command::Sfx("kus".into())
    );
}

/// Commands without `Say` text details, for compact comparisons.
fn kinds(cmds: &[Command]) -> Vec<String> {
    cmds.iter()
        .map(|c| match c {
            Command::Say { text, .. } => format!("say {text}"),
            Command::Show { who, kind, .. } => format!("show {who} {kind:?}"),
            Command::NovelBegin => "novel+".into(),
            Command::NovelEnd => "novel-".into(),
            Command::Bg(b) => format!("bg {b}"),
            Command::GameOver => "game_over".into(),
            Command::MainFinished => "finished".into(),
            other => format!("{other:?}"),
        })
        .collect()
}

#[test]
fn novel_block_opens_and_closes_the_scene() {
    let src = "label a:\n    show ada\n    novel:\n        bg orman\n        show ada sad\n        call b\n        ada \"iç\"\n    show ada\n    ada \"dış\"\nlabel b:\n    ada \"çağrı\"\n    return\n";
    let cmds = run(src, &mut state(), &[]);
    assert_eq!(
        kinds(&cmds),
        [
            "show ada Portrait",
            "novel+",
            "bg orman",
            "show ada Fullbody",
            "say çağrı",
            "say iç",
            "novel-",
            "show ada Portrait",
            "say dış",
            "finished",
        ]
    );
}

#[test]
fn leaving_a_novel_block_closes_it() {
    // `jump` out of the block.
    let src = "label a:\n    novel:\n        ada \"x\"\n        jump b\nlabel b:\n    ada \"y\"\n";
    assert_eq!(
        kinds(&run(src, &mut state(), &[])),
        ["novel+", "say x", "novel-", "say y", "finished"]
    );
    // `end` inside it, and a nested `novel:` is the same scene.
    let src = "label a:\n    novel:\n        novel:\n            ada \"x\"\n        end\n";
    assert_eq!(
        kinds(&run(src, &mut state(), &[])),
        ["novel+", "say x", "novel-", "finished"]
    );
    // Ambient scripts cannot open one: the whole block is skipped.
    let mut v = vm("label a:\n    novel:\n        bg x\n");
    v.start_ambient("a", None);
    let cmds: Vec<Command> = v
        .update(&mut state(), 0.016)
        .into_iter()
        .map(|r| r.command)
        .collect();
    assert!(cmds.is_empty());
}

#[test]
fn emit_runs_matching_hooks_in_order() {
    let src = "label a:\n    emit kapi\n    ada \"önce\"\non kapi:\n    ada \"kanca 1\"\non kapi:\n    ada \"kanca 2\"\non baska:\n    ada \"yok\"\n";
    let cmds = run(src, &mut state(), &[]);
    assert_eq!(says(&cmds), ["önce", "kanca 1", "kanca 2"]);
    // An event nobody listens to does nothing.
    assert_eq!(
        says(&run("label a:\n    emit sessiz\n", &mut state(), &[])),
        Vec::<String>::new()
    );
}

#[test]
fn room_enter_hooks_match_their_room() {
    let src = "on room_enter ev:\n    ada \"ev\"\non room_enter:\n    ada \"her oda\"\nlabel a:\n    end\n";
    let mut v = vm(src);
    let mut s = state();
    assert_eq!(v.run_hooks("room_enter", Some("bahce")), 1);
    assert_eq!(says(&drive(&mut v, &mut s, &[])), ["her oda"]);
    assert_eq!(v.run_hooks("room_enter", Some("ev")), 2);
    assert_eq!(says(&drive(&mut v, &mut s, &[])), ["ev", "her oda"]);
}

#[test]
fn game_over_without_hook_shows_the_default_screen() {
    let src = "label a:\n    ada \"önce\"\n    game_over\n    ada \"asla\"\nlabel b:\n    ada \"kuyrukta\"\n";
    let mut v = vm(src);
    let mut s = state();
    v.queue_main("a", None);
    v.queue_main("b", None);
    let cmds = drive(&mut v, &mut s, &[]);
    // The script stops and queued scripts are dropped.
    assert_eq!(kinds(&cmds), ["say önce", "finished", "game_over"]);
}

#[test]
fn game_over_hook_replaces_the_screen_and_can_fall_back() {
    let src = "label a:\n    game_over\non game_over:\n    if flags.varsayilan:\n        game_over\n    ada \"rüyaymış\"\n";
    let mut s = state();
    assert_eq!(
        kinds(&run(src, &mut s, &[])),
        ["finished", "say rüyaymış", "finished"]
    );
    // `game_over` inside the hook: the default screen after all.
    s.flags.insert("varsayilan".into(), Value::Bool(true));
    assert_eq!(
        kinds(&run(src, &mut s, &[])),
        ["finished", "finished", "game_over"]
    );
}

/// Runs `src` from label `a`, answering every battle with `outcome`.
fn run_battle(src: &str, outcome: BattleOutcome) -> Vec<String> {
    let mut v = vm(src);
    let mut s = state();
    v.queue_main("a", None);
    let mut seen = Vec::new();
    for _ in 0..100 {
        for r in v.update(&mut s, 0.1) {
            match &r.command {
                Command::Battle { .. } => v.reply(r.thread, Reply::Battle(outcome)),
                c if c.waits() => v.reply(r.thread, Reply::Done),
                _ => {}
            }
            seen.push(r.command);
        }
        if !v.main_busy() && v.threads.is_empty() {
            break;
        }
    }
    kinds(&seen)
}

const BATTLE: &str = "label a:\n    battle haydut music savas:\n        on win:\n            ada \"kazandık\"\n        on lose:\n            ada \"kaybettik\"\n    ada \"sonra\"\n";

#[test]
fn battle_waits_and_runs_the_matching_block() {
    let start = "Battle { encounter: \"haydut\", music: Some(\"savas\") }";
    assert_eq!(
        run_battle(BATTLE, BattleOutcome::Win),
        [start, "say kazandık", "say sonra", "finished"]
    );
    assert_eq!(
        run_battle(BATTLE, BattleOutcome::Lose),
        [start, "say kaybettik", "say sonra", "finished"]
    );
}

#[test]
fn battle_without_blocks() {
    // Winning goes on; losing without `on lose:` is a game over.
    let src = "label a:\n    battle haydut\n    ada \"sonra\"\n";
    let start = "Battle { encounter: \"haydut\", music: None }";
    assert_eq!(
        run_battle(src, BattleOutcome::Win),
        [start, "say sonra", "finished"]
    );
    assert_eq!(
        run_battle(src, BattleOutcome::Lose),
        [start, "finished", "game_over"]
    );
    // An `on game_over` hook takes over instead of the default screen.
    let src = "label a:\n    battle haydut:\n        on win:\n            ada \"x\"\n    ada \"asla\"\non game_over:\n    ada \"rüya\"\n";
    assert_eq!(
        run_battle(src, BattleOutcome::Lose),
        [
            "Battle { encounter: \"haydut\", music: None }",
            "finished",
            "say rüya",
            "finished"
        ]
    );
}

#[test]
fn battle_is_forbidden_on_the_ambient_channel() {
    let mut v = vm("label a:\n    battle haydut\n    sfx kus\n");
    let mut s = state();
    v.start_ambient("a", None);
    let cmds: Vec<Command> = v
        .update(&mut s, 0.1)
        .into_iter()
        .map(|r| r.command)
        .collect();
    assert_eq!(cmds, [Command::Sfx("kus".into())]);
}

#[test]
fn money_units() {
    let mut v = vm("label a:\n    give money 25 altın\n    give money 3\n    take money 1 altın\n    give money 2 bakır\n");
    v.set_currency([("altın".to_string(), 10), ("gümüş".to_string(), 1)]);
    let mut s = state();
    v.queue_main("a", None);
    drive(&mut v, &mut s, &[]);
    // 250 + 3 - 10, and the unknown `bakır` counts as the smallest unit.
    assert_eq!(s.wallet, 245);
}

#[test]
fn pipes_format_interpolated_values() {
    let src = "label a:\n    give money 1234\n    ada \"{var:money|para} / {var:money} / {var:money|para|kalin}\"\n    ada \"{var:money|yok} {var:\\\"x\\\"|para}\"\n";
    let mut v = vm(src);
    v.set_pipe(
        "para",
        Box::new(|v| match v {
            Value::Int(n) => Some(format!("{} altın", n / 10)),
            _ => None,
        }),
    );
    v.set_pipe("kalin", Box::new(|v| Some(format!("*{v}*"))));
    let mut s = state();
    v.queue_main("a", None);
    let cmds = drive(&mut v, &mut s, &[]);
    assert_eq!(
        says(&cmds),
        [
            "123 altın / 1234 / *123 altın*",
            // Unknown pipe, or a value the pipe cannot take: left as it is.
            "1234 x"
        ]
    );
}

#[test]
fn console_line_runs_like_a_script() {
    let mut vm = vm("label hedef:\n    set flags.geldi = true\n");
    let mut s = state();
    vm.run_line("set flags.x = 2 + 3").unwrap();
    vm.run_line("give item elma 2").unwrap();
    vm.run_line("jump hedef").unwrap();
    let cmds = drive(&mut vm, &mut s, &[]);
    assert_eq!(s.flags.get("x"), Some(&Value::Int(5)));
    assert_eq!(s.item_count("elma"), 2);
    assert_eq!(s.flags.get("geldi"), Some(&Value::Bool(true)));
    assert!(cmds.iter().any(|c| matches!(c, Command::MainFinished)));

    // Errors point at the typed line, and nothing runs.
    let e = vm.run_line("set = 3").unwrap_err();
    assert_eq!((e.file.as_str(), e.line), (CONSOLE_FILE, 1));
    assert!(e.col <= 5, "{e}");
    let e = vm.run_line("jump yok").unwrap_err();
    assert!(e.message.contains("'yok'"), "{e}");
    assert!(vm.run_line("if flags.x == 5:").is_err());
    assert!(!vm.main_busy());
}
