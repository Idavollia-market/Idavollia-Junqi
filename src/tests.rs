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
    JunqiGame
        .init_game(
            InitGameInput {
                room_id: "junqi".into(),
                config,
                players: players(n),
                rng_seed: 1,
            },
            &mut Seed(1),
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

#[test]
fn open_view_shows_all_ranks() {
    let out = init(2, json!({"mode": "open"}));
    let view = JunqiGame
        .project_view(ProjectViewInput {
            state: out.state,
            viewer: viewer("p1", ViewerAccess::Player),
        })
        .unwrap();
    assert!(view.public_state["pieces"]
        .as_array()
        .unwrap()
        .iter()
        .all(|p| p["v"] == true && p["k"].as_u64().is_some()));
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

#[test]
fn four_player_ready_starts_battle() {
    let mut state = init(4, json!({"mode": "auto"})).state;
    for actor in ["p1", "p2", "p3", "p4"] {
        state = apply(state, actor, "ready", json!({})).state;
    }
    assert_eq!(state.phase.name, "play");
}

fn collect_leaves<'a>(node: &'a LayoutNode, out: &mut Vec<&'a StageComponent>) {
    match node {
        LayoutNode::Row { children, .. } | LayoutNode::Column { children, .. } => {
            assert!(!children.is_empty(), "布局容器不得为空");
            for child in children {
                collect_leaves(child, out);
            }
        }
        LayoutNode::Item { content, props } => {
            if matches!(content, StageComponent::SandboxPanel) {
                assert_eq!(props.height, Some(LayoutSize::Auto));
            }
            out.push(content);
        }
    }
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
        let mut leaves = Vec::new();
        collect_leaves(layouts[0], &mut leaves);
        assert!(leaves.iter().any(|c| matches!(c, StageComponent::SandboxPanel)));
        assert!(leaves.iter().any(|c| matches!(c, StageComponent::PhaseHero)));
        assert!(leaves.iter().any(|c| matches!(c, StageComponent::SeatList)));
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
    check_view(&state, "p1", ViewerAccess::Player, true);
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
    for (n, mode) in [(2, "dark"), (2, "open"), (4, "four")] {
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
            if step < n {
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
