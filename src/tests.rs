//! 棋盘拓扑、碰子、布阵、信息隔离与终局收敛。

use super::*;
use crate::board::Board;
use crate::game::{Game, Stage};
use crate::pieces::{clash, Clash, Rank};
use serde_json::{json, Value};

#[derive(Clone, Copy)]
struct Seed(u64);

impl PluginRng for Seed {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }
}

fn players(n: u32) -> Vec<RoomPlayer> {
    (1..=n)
        .map(|seat_no| RoomPlayer {
            id: format!("p{seat_no}"),
            display_name: format!("{seat_no} 号"),
            player_type: PlayerType::LocalHuman,
            seat_no,
        })
        .collect()
}

fn init(n: u32, config: Value) -> InitGameOutput {
    init_seed(n, config, 1)
}

fn init_seed(n: u32, config: Value, seed: u64) -> InitGameOutput {
    JunqiGame
        .init_game(
            InitGameInput {
                room_id: "junqi".into(),
                config,
                players: players(n),
                rng_seed: seed,
            },
            &mut Seed(seed),
        )
        .unwrap()
}

fn viewer(id: &str, access: ViewerAccess) -> ViewerContext {
    ViewerContext {
        viewer_id: id.into(),
        role_id: None,
        team_id: None,
        access,
    }
}

fn apply(state: PluginState, actor: &str, action_type: &str, payload: Value) -> ApplyActionOutput {
    JunqiGame
        .apply_action(
            ApplyActionInput {
                state,
                actor_id: actor.into(),
                action: GameAction {
                    action_type: action_type.into(),
                    payload,
                    client_req_id: None,
                    expected_phase_seq: None,
                },
            },
            &mut Seed(2),
        )
        .unwrap()
}

#[test]
fn two_player_board_counts() {
    let b = Board::new(false);
    assert_eq!(b.len(), 60);
    assert_eq!(b.nodes.iter().filter(|n| n.site == crate::board::Site::Camp).count(), 10);
    assert_eq!(b.nodes.iter().filter(|n| n.site == crate::board::Site::Hq).count(), 4);
    assert_eq!(b.home_cells(0).len(), 25);
}

#[test]
fn four_player_board_counts() {
    let b = Board::new(true);
    assert_eq!(b.len(), 129);
    assert_eq!(b.nodes.iter().filter(|n| n.site == crate::board::Site::Camp).count(), 20);
    assert_eq!(b.nodes.iter().filter(|n| n.site == crate::board::Site::Hq).count(), 8);
    for side in 0..4 {
        assert_eq!(b.home_cells(side).len(), 25);
    }
}

#[test]
fn clash_table() {
    assert_eq!(clash(Rank::Commander, Rank::Army), Clash::AttackerWins);
    assert_eq!(clash(Rank::Army, Rank::Army), Clash::BothDie);
    assert_eq!(clash(Rank::Engineer, Rank::Mine), Clash::AttackerWins);
    assert_eq!(clash(Rank::Army, Rank::Mine), Clash::DefenderWins);
    assert_eq!(clash(Rank::Bomb, Rank::Flag), Clash::BothDie);
    assert_eq!(clash(Rank::Platoon, Rank::Flag), Clash::AttackerWins);
}

#[test]
fn dark_view_hides_enemy_ranks() {
    let out = init(2, json!({"mode": "dark"}));
    let p1 = JunqiGame
        .project_view(ProjectViewInput {
            state: out.state.clone(),
            viewer: viewer("p1", ViewerAccess::Player),
        })
        .unwrap();
    let p2 = JunqiGame
        .project_view(ProjectViewInput {
            state: out.state.clone(),
            viewer: viewer("p2", ViewerAccess::Player),
        })
        .unwrap();
    let spec = JunqiGame
        .project_view(ProjectViewInput {
            state: out.state,
            viewer: viewer("watch", ViewerAccess::Spectator),
        })
        .unwrap();
    let enemy_hidden = p1.public_state["pieces"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["s"] == 1)
        .all(|p| p["v"] == false && p.get("k").is_none());
    assert!(enemy_hidden);
    assert!(p1.private_state["pieces"].as_array().unwrap().len() == 25);
    assert!(p2.private_state["pieces"].as_array().unwrap()[0]["k"].as_u64().is_some());
    assert_eq!(spec.private_state, json!({}));
    assert!(spec.allowed_actions.is_empty());
}

fn flip_state() -> PluginState {
    init(2, json!({"mode":"flip"})).state
}

fn flip_at(state: PluginState, side: u8, rank: Rank) -> ApplyActionOutput {
    let game = Game::decode_for_test(&state.data);
    let cell = game.pieces.iter()
        .find(|p| p.covered && p.side == side && p.rank == rank as u8).unwrap().cell.unwrap();
    let actor = state.phase.active_speaker_id.clone().unwrap();
    apply(state, &actor, "flip", json!({"cell":cell}))
}

#[test]
fn flip_start_is_shuffled_private_and_reproducible() {
    let state = flip_state();
    assert_eq!(state.phase.name, "play");
    assert_eq!(state.data, init(2, json!({"mode":"open"})).state.data);
    let other = init_seed(2, json!({"mode":"flip"}), 42).state;
    assert_ne!(state.data["pieces"], other.data["pieces"]);
    assert!(state.identities.values().all(|i| i.team_id.is_none() && i.role_id.is_none()));
    let game = Game::decode_for_test(&state.data);
    let board = game.board();
    let cells = game.covered_cells();
    assert_eq!(cells.len(), 50);
    assert_eq!(cells, (0..60).filter(|&c| !board.is_camp(c)).collect::<Vec<_>>());
    for side in 0..2 {
        let mut counts = [0; 12];
        for p in game.pieces.iter().filter(|p| p.side == side) {
            counts[p.rank as usize] += 1;
        }
        assert_eq!(counts, [1,3,2,3,3,3,2,2,2,2,1,1]);
    }
    for (id, access) in [("p1",ViewerAccess::Player), ("p2",ViewerAccess::Player),
        ("spec",ViewerAccess::Spectator), ("gm",ViewerAccess::GameMaster)] {
        let v = viewer(id, access);
        let view = game.project(v.clone());
        let other_view = Game::decode_for_test(&other.data).project(v);
        assert_eq!(json!(view), json!(other_view));
        assert!(view.private_state.get("pieces").is_none());
        assert!(view.public_state["pieces"].as_array().unwrap().iter().all(|p|
            p["v"] == false && p.get("s").is_none() && p.get("k").is_none()));
        if id == "p1" {
            assert_eq!(view.allowed_actions.len(), 1);
            assert_eq!(view.allowed_actions[0].action_type, "flip");
            assert_eq!(view.allowed_actions[0].payload_schema["properties"]["cell"]["enum"], json!(cells));
        } else {
            assert!(view.allowed_actions.is_empty());
        }
    }
}

#[test]
fn first_engineer_sets_colors_and_hands_over_to_opponent() {
    for first in [true, false] {
        for color in 0..2u8 {
            let mut state = flip_state();
            if !first {
                state = flip_at(state, 1, Rank::Army).state;
                let g = Game::decode_for_test(&state.data);
                assert!(g.pending_color() && g.legal_moves(1).is_empty());
            }
            let actor = if first { "p1" } else { "p2" };
            let opponent = if first { "p2" } else { "p1" };
            let out = flip_at(state, color, Rank::Engineer);
            let game = Game::decode_for_test(&out.state.data);
            assert_eq!(out.events.len(), 1);
            let cell = out.events[0].payload["cell"].as_u64().unwrap();
            assert_eq!(game.side_of(actor), Some(color as usize));
            assert_eq!(out.state.phase.active_speaker_id.as_deref(), Some(opponent));
            assert_eq!(out.state.identities[actor].team_id.as_deref(), Some(pieces::side_key(color, false)));
            let view = game.project(viewer(opponent, ViewerAccess::Player));
            assert_eq!(view.private_state["side"], json!(1-color));
            for bad in [json!({"cell":cell}), json!({"cell":11}), json!({"cell":65536}), json!({})] {
                assert!(game.parse(opponent, &GameAction {
                    action_type:"flip".into(), payload:bad, client_req_id:None, expected_phase_seq:None
                }).is_err());
            }
            let next = flip_at(out.state, color, Rank::Engineer);
            assert_eq!(next.state.phase.active_speaker_id.as_deref(), Some(actor));
            assert_eq!(Game::decode_for_test(&next.state.data).side_of(actor), Some(color as usize));
        }
    }
}

fn position(pieces: &[(u8,Rank,u16,bool)]) -> Game {
    let mut game = Game::decode_for_test(&flip_state().data);
    game.red_seat = Some(1);
    game.pieces = pieces.iter().map(|&(side,rank,cell,covered)| game::Piece {
        side, rank: rank as u8, cell: Some(cell), covered,
    }).collect();
    game
}

#[test]
fn covered_blockers_hq_and_flag_protection() {
    let mut game = position(&[
        (0,Rank::Army,1,false), (0,Rank::Division,5,false),
        (1,Rank::Flag,2,false), (1,Rank::Mine,6,true),
    ]);
    let moves = game.legal_moves(0);
    assert!(moves.contains(&(1,0)));
    assert!(!moves.contains(&(1,2)) && !moves.contains(&(5,6)) && !moves.contains(&(5,7)));
    assert!(game.legal_moves(1).is_empty());
    let view = game.project(viewer("p2", ViewerAccess::Player));
    assert_eq!(view.allowed_actions.len(), 2);
    game.pieces[3].covered = false;
    assert!(!game.legal_moves(0).contains(&(1,2)));
    game.pieces[3].cell = None;
    assert!(game.legal_moves(0).contains(&(1,2)));
    game.apply("p2", game::Cmd::March { from:1, to:2 }, &mut vec![]);
    let result = game.result.unwrap();
    assert_eq!(result.winner_ids, ["p2"]);
    assert_eq!(result.winning_teams, ["red"]);
}

#[test]
fn commander_loss_does_not_reveal_flag_or_skip_last_flip() {
    let mut game = position(&[
        (0,Rank::Bomb,5,false), (1,Rank::Commander,6,false), (1,Rank::Flag,7,true),
        (0,Rank::Engineer,8,false),
    ]);
    let mut events = Vec::new();
    game.apply("p2", game::Cmd::March { from:5, to:6 }, &mut events);
    assert_eq!(game.stage, Stage::Play);
    assert_eq!(events.len(), 1);
    assert!(!game.flag_shown[1]);
    assert_eq!(game.covered_cells(), [7]);
    assert_eq!(game.fallback("p1").unwrap().action_type, "flip");
    game.apply("p1", game::Cmd::Flip {cell:7}, &mut events);
    assert!(game.flag_shown[1]);
    assert_eq!(game.stage, Stage::Play);
    game.apply("p2", game::Cmd::March {from:8,to:9}, &mut events);
    assert_eq!(game.result.unwrap().winner_ids, ["p2"]);
}

#[test]
fn clearing_last_mine_unlocks_flag_for_next_move() {
    for clearer in [Rank::Engineer, Rank::Bomb] {
        let mut game = position(&[
            (0, clearer, 5, false), (1, Rank::Mine, 6, false),
            (0, Rank::Army, 1, false), (1, Rank::Flag, 2, false),
            (1, Rank::Platoon, 9, false),
        ]);
        assert!(!game.legal_moves(0).contains(&(1, 2)));
        assert!(game.legal_moves(0).contains(&(5, 6)));
        game.apply("p2", game::Cmd::March {from: 5, to: 6}, &mut vec![]);
        assert_eq!(game.mines_left(1), 0);
        assert_eq!(game.pieces[0].cell.is_some(), clearer == Rank::Engineer);
        assert!(game.legal_moves(0).contains(&(1, 2)));
    }
}

#[test]
fn flip_long_quiet_play_draws_only_at_hand_limit() {
    let mut game = position(&[
        (0, Rank::Army, 5, false), (1, Rank::Army, 9, false),
    ]);
    game.idle = 30;
    game.ply = 359;
    game.apply("p2", game::Cmd::March {from: 5, to: 6}, &mut vec![]);
    assert_eq!(game.stage, Stage::Play);
    game.apply("p1", game::Cmd::March {from: 9, to: 8}, &mut vec![]);
    let result = game.result.unwrap();
    assert!(result.winner_ids.is_empty());
    assert_eq!(result.reason, "ply_limit");
}

#[test]
fn flip_fallback_terminates() {
    for seed in 1..=10 {
        let mut state = init_seed(2, json!({"mode":"flip"}), seed).state;
        for _ in 0..360 {
            let Some(actor) = state.phase.active_speaker_id.clone() else {break};
            let action = Game::decode_for_test(&state.data).fallback(&actor).unwrap();
            state = apply(state, &actor, &action.action_type, action.payload).state;
        }
        assert_eq!(state.phase.name, "over");
    }
}

#[test]
fn deploy_then_fallback_can_finish() {
    let mut state = init(2, json!({"mode": "dark"})).state;
    for actor in ["p1", "p2"] {
        state = apply(state, actor, "ready", json!({})).state;
    }
    let game = Game::decode_for_test(&state.data);
    assert_eq!(game.stage, Stage::Play);
    let mut guard = 0;
    while guard < 400 {
        guard += 1;
        if JunqiGame
            .check_victory(CheckVictoryInput {
                state: state.data.clone(),
            })
            .unwrap()
            .is_some()
        {
            return;
        }
        let actor = state.phase.active_speaker_id.clone().unwrap();
        let action = JunqiGame
            .get_fallback_action(FallbackActionInput {
                state: state.clone(),
                actor_id: actor.clone(),
            })
            .unwrap()
            .expect("fallback");
        state = JunqiGame
            .apply_action(
                ApplyActionInput {
                    state,
                    actor_id: actor,
                    action,
                },
                &mut Seed(3),
            )
            .unwrap()
            .state;
    }
    panic!("兜底未能在限定步数内终局");
}

#[test]
fn four_player_legal_moves_terminate() {
    let out = init(4, json!({"mode": "auto"}));
    let mut game = Game::decode_for_test(&out.state.data);
    game.stage = Stage::Play;
    game.deployed = vec![true; 4];
    let moves = game.legal_moves(0);
    assert!(!moves.is_empty());
}

fn can_submit(state: &PluginState, actor: &str, action_type: &str, payload: Value) -> bool {
    let result = JunqiGame.validate_action(ValidateActionInput {
        state: state.data.clone(),
        actor_id: actor.into(),
        action: GameAction {
            action_type: action_type.into(),
            payload,
            client_req_id: None,
            expected_phase_seq: None,
        },
    }).unwrap();
    matches!(result, ValidationResult::Valid)
}

#[test]
fn concurrent_deploy_locks_individual_seats_then_starts_in_order() {
    for order in [vec!["p2","p1"], vec!["p3","p1","p4","p2"]] {
        let n = order.len();
        let mut state = init(n as u32, json!({"mode":"auto"})).state;
        for (i, &actor) in order.iter().enumerate() {
            assert_eq!(state.phase.floor_mode, FloorMode::Concurrent);
            assert!(state.phase.active_speaker_id.is_none());
            let game = Game::decode_for_test(&state.data);
            for (j, &id) in order.iter().enumerate() {
                let v = game.project(viewer(id, ViewerAccess::Player));
                assert_eq!(v.floor_mode, FloorMode::Concurrent);
                assert!(v.active_speaker_id.is_none() && v.public_state["turn"].is_null());
                assert_eq!(v.allowed_actions.len(), if j < i { 0 } else { 1 });
                assert_eq!(v.private_state["ready"], json!(j < i));
                assert_eq!(can_submit(&state, id, "ready", json!({})), j >= i);
                assert_eq!(game.fallback(id).is_some(), j >= i);
            }
            assert!(!can_submit(&state, actor, "march", json!({"from":5,"to":6})));
            let out = apply(state, actor, "ready", json!({}));
            assert!(!out.reenter_phase);
            assert_eq!(out.events.iter().filter(|e| e.event_type=="battle_start").count(),
                       usize::from(i+1 == n));
            state = out.state;
        }
        assert_eq!(state.phase.name, "play");
        assert_eq!(state.phase.floor_mode, FloorMode::Sequential);
        assert_eq!(state.phase.active_speaker_id.as_deref(), Some("p1"));
        assert!(!can_submit(&state,"p1","ready",json!({})));
        let game = Game::decode_for_test(&state.data);
        assert!(game.fallback("p2").is_none());
        let action = game.fallback("p1").unwrap();
        let out = apply(state, "p1", &action.action_type, action.payload);
        assert_eq!(out.state.phase.active_speaker_id.as_deref(), Some("p2"));
    }
}

fn deployment(state: &PluginState, side: usize) -> Vec<u8> {
    let game = Game::decode_for_test(&state.data);
    let mut pieces: Vec<_> = game.pieces.iter()
        .filter(|p| p.side as usize == side)
        .map(|p| (p.cell.unwrap(), p.rank)).collect();
    pieces.sort_unstable();
    pieces.into_iter().map(|(_, rank)| rank).collect()
}

#[test]
fn simultaneous_formations_lock_once_without_disclosing_changes() {
    for n in [2, 4] {
        let mut state = init(n, json!({"mode":"auto"})).state;
        for seat in (1..=n).rev() {
            let id = format!("p{seat}");
            let other = if seat == 1 { "p2" } else { "p1" };
            let side = (seat - 1) as usize;
            let mut ranks = deployment(&state, side);
            let pos = |r: Rank| ranks.iter().position(|&k| k == r as u8).unwrap();
            let (army, cmd, eng) = (pos(Rank::Army), pos(Rank::Commander), pos(Rank::Engineer));
            ranks.swap(army, cmd);
            ranks.swap(cmd, eng);
            let payload = json!({"formation": ranks});
            assert!(can_submit(&state, &id, "ready", payload.clone()));
            assert!(!can_submit(&state, &id, "swap", json!({"a":5,"b":7})));
            let default = apply(state.clone(), &id, "ready", json!({}));
            let out = apply(state, &id, "ready", payload.clone());
            assert!(!out.reenter_phase);
            assert_eq!(json!(out.events), json!(default.events));
            state = out.state;
            assert_eq!(deployment(&state, side), ranks);
            assert!(!can_submit(&state, &id, "ready", payload));
            let after = Game::decode_for_test(&state.data);
            let baseline = Game::decode_for_test(&default.state.data);
            for v in [viewer(other, ViewerAccess::Player), viewer("watch", ViewerAccess::Spectator)] {
                assert_eq!(json!(baseline.project(v.clone())), json!(after.project(v)));
            }
        }
        assert_eq!(state.phase.name, "play");
    }
}

#[test]
fn malformed_or_illegal_formations_cannot_lock() {
    let state = init(2, json!({"mode":"dark"})).state;
    let ranks = deployment(&state, 0);
    for malformed in [json!([]), json!({"formation":null}), json!({"formation":[1,2]}),
        json!({"formation": ranks, "side":1}), json!({"formation":vec![0;25]})] {
        assert!(!can_submit(&state, "p1", "ready", malformed));
    }
    for rank in [Rank::Flag, Rank::Mine, Rank::Bomb] {
        let mut bad = ranks.clone();
        let i = bad.iter().position(|&k| k == rank as u8).unwrap();
        bad.swap(i, 24);
        assert!(!can_submit(&state, "p1", "ready", json!({"formation":bad})));
    }
    let mut overflow = json!(ranks);
    overflow[0] = json!(257);
    assert!(!can_submit(&state, "p1", "ready", json!({"formation":overflow})));
    assert!(can_submit(&state, "p1", "ready", json!({})));
}

#[test]
fn flip_still_starts_sequentially() {
    let state = flip_state();
    assert_eq!(state.phase.floor_mode, FloorMode::Sequential);
    assert_eq!(state.phase.active_speaker_id.as_deref(), Some("p1"));
    assert!(!can_submit(&state, "p2", "flip", json!({"cell":0})));
    assert!(!can_submit(&state, "p1", "ready", json!({})));
}

#[test]
fn schema_1_3_layout_and_viewers() {
    let mut state = init(2, json!({"mode": "dark"})).state;
    let check_view = |st: &PluginState, id: &str, access: ViewerAccess, expect_drawer: bool| {
        let view = JunqiGame
            .project_view(ProjectViewInput {
                state: st.clone(),
                viewer: viewer(id, access),
            })
            .unwrap();
        let layouts: Vec<_> = view
            .ui_directives
            .iter()
            .filter_map(|d| match d {
                UiDirective::Layout { root } => Some(root),
                _ => None,
            })
            .collect();
        assert_eq!(layouts.len(), 1, "每份投影必须包含且仅包含一棵 layout");
        match layouts[0] {
            LayoutNode::Item {
                content: StageComponent::NamedSandboxPanel { panel_id },
                props,
            } => {
                assert_eq!(panel_id, "board");
                assert_eq!(props.height, Some(LayoutSize::Vh(90)));
            }
            _ => panic!("布阵和行棋阶段均仅展示棋盘面板"),
        }
        let has_drawer = view
            .ui_directives
            .iter()
            .any(|d| matches!(d, UiDirective::SecretDrawer { .. }));
        assert_eq!(has_drawer, expect_drawer);
        assert!(view
            .ui_directives
            .iter()
            .any(|d| matches!(d, UiDirective::RulesGuide { .. })));
    };
    // 布阵草稿只在棋盘预览，开战后再展示已锁定的私密抽屉。
    check_view(&state, "p1", ViewerAccess::Player, false);
    check_view(&state, "watch", ViewerAccess::Spectator, false);
    check_view(&state, "gm", ViewerAccess::GameMaster, true);
    for actor in ["p1", "p2"] {
        state = apply(state, actor, "ready", json!({})).state;
    }
    check_view(&state, "p1", ViewerAccess::Player, true);
    check_view(&state, "watch", ViewerAccess::Spectator, false);
}

#[test]
fn presentation_move_and_combat() {
    let ev = GameEvent {
        seq: 7,
        event_type: "piece_moved".into(),
        actor_id: Some("p1".into()),
        visibility: VisibilityScope::Public,
        payload: json!({
            "from": 10,
            "to": 15,
            "asset": "back-red",
            "combat": true,
            "summary": "同尽"
        }),
        created_at_ms: 0,
    };
    let pres = crate::presentation::project(&[ev]).expect("应生成演出");
    assert_eq!(pres.batch_id, "7");
    assert_eq!(pres.cues.len(), 2);
}

impl Game {
    fn decode_for_test(data: &Value) -> Self {
        serde_json::from_value(data.clone()).unwrap()
    }
}

// 用 cargo test export_panel_views -- --ignored 导出沙盒验收局面，不进入发布包。
#[test]
#[ignore]
fn export_panel_views() {
    let mut views = serde_json::Map::new();
    for (n, mode) in [(2, "dark"), (2, "flip"), (4, "four")] {
        let mut state = init(n, json!({"mode":mode})).state;
        for step in 0..=n+1 {
            for seat in 0..=n {
                let access = if seat == 0 { ViewerAccess::Spectator } else { ViewerAccess::Player };
                let view = JunqiGame.project_view(ProjectViewInput {
                    state: state.clone(),
                    viewer: viewer(&format!("p{seat}"), access),
                }).unwrap();
                views.insert(format!("{mode}-{step}-{seat}"), json!(view));
            }
            if mode == "flip" {
                state = match step {
                    0 => flip_at(state, 0, Rank::Army).state,
                    1 => flip_at(state, 0, Rank::Engineer).state,
                    2 => flip_at(state, 1, Rank::Engineer).state,
                    _ => break,
                };
            } else if step < n {
                state = apply(state, &format!("p{}", step+1), "ready", json!({})).state;
            } else if step == n {
                let game = Game::decode_for_test(&state.data);
                let (from, to) = game.legal_moves(0)[0];
                state = apply(state, "p1", "march", json!({"from":from,"to":to})).state;
            }
        }
    }
    std::fs::write("target/views.json", serde_json::to_vec(&views).unwrap()).unwrap();
}

#[test]
fn reject_three_seats_and_out_of_range_coordinates() {
    assert!(crate::game::Config::read(json!({"mode":"auto"}),3).is_err());
    let mut state = init(2,json!({"mode":"dark"})).state;
    for seat in ["p1","p2"] {
        state=apply(state,seat,"ready",json!({})).state;
    }
    let game=Game::decode_for_test(&state.data);
    let (from,to)=game.legal_moves(0)[0];
    let action=GameAction {action_type:"march".into(),payload:json!({"from":u32::from(from)+65536,"to":to}),expected_phase_seq:None,client_req_id:None};
    assert!(game.parse("p1",&action).is_err());
}
#[test]
fn only_engineer_can_turn_on_an_open_rail_and_cannot_cross_blockers() {
    // 第二行中点经端点转向纵轨，两个出口都堵住后不可达。
    for rank in [Rank::Engineer, Rank::Army] {
        let mut game = position(&[(0, rank, 7, false)]);
        assert!(game.legal_moves(0).contains(&(7, 5)));
        assert_eq!(game.legal_moves(0).contains(&(7, 25)), rank == Rank::Engineer);
        for cell in [6, 8] {
            game.pieces.push(game::Piece {
                side: 1, rank: Rank::Platoon as u8, cell: Some(cell), covered: false,
            });
        }
        assert!(game.legal_moves(0).contains(&(7, 6)));
        assert!(!game.legal_moves(0).contains(&(7, 25)));
    }
}

#[test]
fn last_flag_capture_credits_both_partners_on_either_team() {
    for (side, team, ids) in [(0u8, "sn", ["p1", "p3"]), (1, "ew", ["p2", "p4"])] {
        let mut game = Game::decode_for_test(&init(4, json!({"mode":"four"})).state.data);
        game.stage = Stage::Play;
        game.deployed.fill(true);
        game.turn = side as usize;
        let enemy = 1 - side;
        game.alive[enemy as usize + 2] = false;
        game.pieces = vec![
            game::Piece { side, rank: Rank::Engineer as u8, cell: Some(5), covered: false },
            game::Piece { side: enemy, rank: Rank::Flag as u8, cell: Some(6), covered: false },
        ];
        assert!(game.legal_moves(side).contains(&(5, 6)));
        game.apply(ids[0], game::Cmd::March { from: 5, to: 6 }, &mut vec![]);
        let result = game.result.unwrap();
        assert_eq!(result.winning_teams, [team]);
        assert_eq!(result.winner_ids, ids);
    }
}
