//! 按视角裁剪棋盘、暗子与可用动作。

use alloc::{format, vec, vec::Vec};
use plugin_sdk::abi::*;
use serde_json::{json, Value};

use crate::board::{Board, Site};
use crate::game::{rail_lines, Game, Stage};
use crate::pieces::{side_key, side_name, Rank};

impl Game {
    fn privileged(viewer: &ViewerContext) -> bool {
        matches!(
            viewer.access,
            ViewerAccess::GameMaster | ViewerAccess::AuthorizedReplay | ViewerAccess::AuthorizedSpectator
        )
    }

    fn sees_rank(&self, viewer: &ViewerContext, side: u8, rank: u8, cell: u16) -> bool {
        if self.flip || Self::privileged(viewer) || self.stage == Stage::Over {
            return true;
        }
        if viewer.access == ViewerAccess::Player {
            if let Some(me) = self.side_of(&viewer.viewer_id) {
                if me as u8 == side {
                    return true;
                }
            }
        }
        rank == Rank::Flag as u8 && self.flag_shown[side as usize] && self.flag_cell_public(side) == Some(cell)
    }

    fn flag_cell_public(&self, side: u8) -> Option<u16> {
        self.pieces
            .iter()
            .find(|p| p.side == side && p.rank == Rank::Flag as u8)
            .and_then(|p| p.cell)
    }

    fn public(&self, viewer: &ViewerContext, board: &Board, lines: &[Vec<u16>]) -> Value {
        let cells: Vec<_> = board
            .nodes
            .iter()
            .enumerate()
            .map(|(i, n)| {
                json!({
                    "i": i,
                    "x": n.x,
                    "y": n.y,
                    "k": match n.site { Site::Post => 0, Site::Camp => 1, Site::Hq => 2 },
                    "r": n.rail,
                    "h": n.owner_home,
                    "lr": n.local_row
                })
            })
            .collect();
        let pieces: Vec<_> = self
            .pieces
            .iter()
            .filter_map(|p| {
                let cell = p.cell?;
                if p.covered {
                    return Some(json!({"c": cell, "v": false}));
                }
                let show = self.sees_rank(viewer, p.side, p.rank, cell);
                let mut item = json!({
                    "c": cell,
                    "s": p.side,
                    "v": show
                });
                if show {
                    item["k"] = json!(p.rank);
                }
                Some(item)
            })
            .collect();
        let mut data = json!({
            "summary": self.last,
            "mode": if self.four { "four" } else if self.flip { "flip" } else { "dark" },
            "four": self.four,
            "flip": self.flip,
            "stage": self.stage.key(),
            "ply": self.ply,
            "idle": self.idle,
            "turn": (self.stage != Stage::Deploy).then_some(self.turn),
            "alive": self.alive,
            "alive_ids": self.seats.iter().enumerate().filter(|(i,_)| self.alive[*i]).map(|(_,s)| s.actor_id.clone()).collect::<Vec<_>>(),
            "ready": self.deployed,
            "flag_shown": self.flag_shown,
            "rank_lexicon": Rank::ALL.iter().map(|r| r.name()).collect::<Vec<_>>(),
            "side_lexicon": (0..self.seats.len() as u8).map(|s| side_name(s, self.four)).collect::<Vec<_>>(),
            "asset_lexicon": (0..self.seats.len() as u8)
                .flat_map(|s| {
                    let key = side_key(s, self.four);
                    core::iter::once(format!("back-{key}")).chain(Rank::ALL.iter().map(move |r| format!("{key}-{}", r.key())))
                })
                .collect::<Vec<_>>(),
            "board": {
                "w": if self.four { 17 } else { 5 },
                "h": if self.four { 17 } else { 12 },
                "lines": lines,
                "roads": undirected_edges(&board.road),
                "rails": undirected_edges(&board.rail)
            },
            "result": self.result
        });
        if self.flip {
            data["red_seat"] = json!(self.red_seat);
            data["mines_left"] = json!([self.mines_left(0), self.mines_left(1)]);
        }
        data["board"]["cells"] = Value::Array(cells);
        data["pieces"] = Value::Array(pieces);
        data
    }

    fn private(&self, viewer: &ViewerContext) -> Value {
        if viewer.access != ViewerAccess::Player {
            return json!({});
        }
        let Some(side) = self.side_of(&viewer.viewer_id) else {
            return json!({});
        };
        if self.flip {
            return json!({
                "seat": self.seat_index(side),
                "side": (!self.pending_color()).then_some(side)
            });
        }
        let pieces: Vec<_> = self
            .pieces
            .iter()
            .filter(|p| p.side as usize == side)
            .filter_map(|p| p.cell.map(|c| json!({"c": c, "k": p.rank})))
            .collect();
        json!({"side": side, "pieces": pieces, "ready": self.deployed[side]})
    }

    fn actions(&self, viewer: &ViewerContext, board: &Board, lines: &[Vec<u16>]) -> Vec<AllowedAction> {
        if viewer.access != ViewerAccess::Player || self.stage == Stage::Over {
            return vec![];
        }
        let Some(side) = self.side_of(&viewer.viewer_id) else {
            return vec![];
        };
        if !self.can_act(side) {
            return vec![];
        }
        if self.stage == Stage::Deploy {
            return vec![AllowedAction {
                action_type: "ready".into(),
                label: "布阵完毕".into(),
                payload_schema: json!({
                    "type": "object",
                    "additionalProperties": false,
                    "properties": {
                        "formation": {
                            "title": "阵型",
                            "description": "本方 25 个格子按格号升序排列的兵种编号，省略则使用默认阵型。",
                            "type": "array", "minItems": 25, "maxItems": 25,
                            "items": {"type":"integer", "minimum":0, "maximum":11}
                        }
                    }
                }),
            }];
        }
        let mut actions = Vec::new();
        if self.flip {
            let cells = self.covered_cells();
            if !cells.is_empty() {
                actions.push(AllowedAction {
                    action_type: "flip".into(),
                    label: "翻棋".into(),
                    payload_schema: json!({
                        "type":"object", "additionalProperties":false, "required":["cell"],
                        "properties":{"cell":{"title":"扣子所在格","type":"integer","enum":cells}}
                    }),
                });
            }
        }
        let moves = self.moves_on(side as u8, board, lines);
        if moves.is_empty() {
            return actions;
        }
        let mut by_from: alloc::collections::BTreeMap<u16, Vec<u16>> = alloc::collections::BTreeMap::new();
        for (from, to) in moves {
            by_from.entry(from).or_default().push(to);
        }
        let branches: Vec<_> = by_from
            .into_iter()
            .map(|(from, tos)| {
                json!({
                    "additionalProperties": false,
                    "required": ["from", "to"],
                    "properties": {
                        "from": {"const": from},
                        "to": {"enum": tos}
                    }
                })
            })
            .collect();
        actions.push(AllowedAction {
            action_type: "march".into(),
            label: "走棋".into(),
            payload_schema: json!({
                "type": "object",
                "properties": {
                    "from": {"title": "起点"},
                    "to": {"title": "落点"}
                },
                "oneOf": branches
            }),
        });
        actions
    }

    pub fn project(&self, viewer: ViewerContext) -> ProjectedView {
        let phase = self.phase();
        let board = self.board();
        let lines = rail_lines(&board);
        let mut directives = vec![layout(
            item(StageComponent::NamedSandboxPanel { panel_id: "board".into() })
                .key("board")
                .height(vh(90)),
        )];
        if !self.flip && self.stage != Stage::Deploy && viewer.access == ViewerAccess::Player {
            if let Some(side) = self.side_of(&viewer.viewer_id) {
                let entries = self
                    .pieces
                    .iter()
                    .filter(|p| p.side as usize == side)
                    .filter_map(|p| {
                        let cell = p.cell?;
                        let rank = Rank::from_u8(p.rank)?;
                        Some(SecretEntry {
                            label: format!("格 {cell}"),
                            content: rank.name().into(),
                            asset_id: Some(format!("{}-{}", side_key(side as u8, self.four), rank.key())),
                        })
                    })
                    .collect();
                directives.push(UiDirective::SecretDrawer {
                    entries,
                    press_to_reveal: true,
                });
            }
        } else if !self.flip && Self::privileged(&viewer) {
            let entries = self
                .pieces
                .iter()
                .filter_map(|p| {
                    let cell = p.cell?;
                    let rank = Rank::from_u8(p.rank)?;
                    Some(SecretEntry {
                        label: format!("{} 格 {cell}", side_name(p.side, self.four)),
                        content: rank.name().into(),
                        asset_id: Some(format!("{}-{}", side_key(p.side, self.four), rank.key())),
                    })
                })
                .collect();
            directives.push(UiDirective::SecretDrawer {
                entries,
                press_to_reveal: false,
            });
        }
        directives.push(UiDirective::RulesGuide {
            title: "军棋规则提要".into(),
            sections: vec![GuideSection {
                heading: "本局提要".into(),
                paragraphs: if self.flip { vec![
                    "双方轮流翻开一枚扣子。首个翻出工兵的人执该颜色，另一人执另一色。此后每手可翻一枚，或走一步己方明子。".into(),
                    "扣子不能被攻击或跨越。公路一步，铁路直行，工兵可在铁路转弯。行营内免受攻击，大本营可进出。军旗与地雷不能移动。".into(),
                    "工兵排雷后存活，炸弹与地雷同尽。敌方三雷全清后，任一可移动棋子吃掉已翻开的敌旗即胜。无扣子且无棋可走判负，满 360 手未分胜负则和棋。".into(),
                ] } else { vec![
                    "各方同时布阵。拖动或依次点选两枚己方棋子即可交换，可撤销。最后在底部确认布阵，全部确认后红军先行。".into(),
                    "公路一步，铁路畅通可滑行；工兵可在铁路拐弯。行营内棋子不受攻击。大本营、地雷和军旗不能再移动。".into(),
                    "夺旗或使对方无子可走即胜。暗棋中只有己方看见兵种，司令阵亡后军旗亮明。".into(),
                ] },
            }],
        });
        ProjectedView {
            room_id: self.room.clone(),
            viewer_id: viewer.viewer_id.clone(),
            phase: phase.name,
            phase_seq: 0,
            round_num: phase.round_num,
            floor_mode: phase.floor_mode,
            active_speaker_id: phase.active_speaker_id,
            players: self
                .seats
                .iter()
                .map(|s| PlayerSeatView {
                    actor_id: s.actor_id.clone(),
                    seat_no: s.seat_no,
                    display_name: s.display_name.clone(),
                })
                .collect(),
            public_state: self.public(&viewer, &board, &lines),
            private_state: if viewer.access == ViewerAccess::Spectator {
                json!({})
            } else {
                self.private(&viewer)
            },
            allowed_actions: self.actions(&viewer, &board, &lines),
            ui_directives: directives,
        }
    }
}

/// 把邻接表收成无向边，供沙盘绘制公路和铁路。
fn undirected_edges(adj: &[Vec<u16>]) -> Vec<[u16; 2]> {
    let mut edges = Vec::new();
    for (a, neighbors) in adj.iter().enumerate() {
        for &b in neighbors {
            if (a as u16) < b {
                edges.push([a as u16, b]);
            }
        }
    }
    edges
}
