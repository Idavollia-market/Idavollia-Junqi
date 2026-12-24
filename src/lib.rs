//! 军棋插件：二人暗棋、翻棋与四国军棋。权威状态由宿主保存，视角裁剪在投影阶段完成。

#![cfg_attr(not(test), no_std)]
extern crate alloc;
#[cfg(not(test))]
extern crate std;

mod board;
mod game;
mod pieces;
mod presentation;
mod view;
#[cfg(test)]
mod tests;

use alloc::{collections::BTreeSet, string::ToString, vec, vec::Vec};
use game::{Config, Game, Seat};
use plugin_sdk::{abi::*, export_plugin, AtpPlugin, PluginRng};
use serde_json::Value;

/// 无状态裁判入口。
#[derive(Default)]
pub struct JunqiGame;

fn decode(data: Value) -> Result<Game, AbiError> {
    serde_json::from_value(data).map_err(|e| AbiError::new("invalid_state", e.to_string()))
}

fn encode(game: &Game) -> Result<Value, AbiError> {
    serde_json::to_value(game).map_err(|e| AbiError::new("state_encode", e.to_string()))
}

impl AtpPlugin for JunqiGame {
    fn init_game(&self, mut input: InitGameInput, rng: &mut impl PluginRng) -> Result<InitGameOutput, AbiError> {
        input.players.retain(|p| p.player_type != PlayerType::Gm);
        input.players.sort_by_key(|p| p.seat_no);
        let mut ids = BTreeSet::new();
        let mut seats_no = BTreeSet::new();
        if input.players.iter().any(|p| {
            p.seat_no == 0
                || p.id.trim().is_empty()
                || p.display_name.trim().is_empty()
                || p.player_type == PlayerType::Npc
                || !ids.insert(p.id.clone())
                || !seats_no.insert(p.seat_no)
        }) {
            return Err(AbiError::new("invalid_players", "席位标识、座号和昵称必须有效且唯一。"));
        }
        let n = input.players.len();
        if n != 2 && n != 4 {
            return Err(AbiError::new("invalid_players", "军棋只支持两人或四人。"));
        }
        let (config, four, flip) = Config::read(input.config, n)?;
        let seats: Vec<Seat> = input
            .players
            .into_iter()
            .map(|p| Seat {
                actor_id: p.id,
                seat_no: p.seat_no,
                display_name: p.display_name,
            })
            .collect();
        let identities = seats
            .iter()
            .enumerate()
            .map(|(i, s)| {
                (
                    s.actor_id.clone(),
                    PlayerIdentity {
                        role_id: (!flip).then(|| pieces::side_key(i as u8, four).into()),
                        team_id: (!flip).then(|| if four {
                            if i % 2 == 0 { "sn".into() } else { "ew".into() }
                        } else {
                            pieces::side_key(i as u8, false).into()
                        }),
                    },
                )
            })
            .collect();
        let game = Game::new(input.room_id, seats, config, four, flip, rng);
        Ok(InitGameOutput {
            state: PluginState {
                phase: game.phase(),
                data: encode(&game)?,
                identities,
            },
            events: vec![game::event(
                "game_created",
                None,
                serde_json::json!({"summary": game.last, "four": four, "flip": flip}),
            )],
        })
    }

    fn project_view(&self, input: ProjectViewInput) -> Result<ProjectedView, AbiError> {
        Ok(decode(input.state.data)?.project(input.viewer))
    }

    fn validate_action(&self, input: ValidateActionInput) -> Result<ValidationResult, AbiError> {
        Ok(match decode(input.state)?.parse(&input.actor_id, &input.action) {
            Ok(_) => ValidationResult::Valid,
            Err(message) => ValidationResult::Invalid {
                code: "illegal_action".into(),
                message,
                hint: Some("请按当前阶段选择合法的布阵、翻棋或走棋。".into()),
            },
        })
    }

    fn apply_action(&self, input: ApplyActionInput, _rng: &mut impl PluginRng) -> Result<ApplyActionOutput, AbiError> {
        let mut state = input.state;
        let mut game = decode(state.data)?;
        let cmd = game
            .parse(&input.actor_id, &input.action)
            .map_err(|msg| AbiError::new("illegal_action", msg))?;
        let mut events = vec![];
        let pending = game.pending_color();
        game.apply(&input.actor_id, cmd, &mut events);
        if pending && !game.pending_color() {
            for side in 0..2 {
                let seat = &game.seats[game.seat_index(side)];
                let color = pieces::side_key(side as u8, false);
                state.identities.insert(seat.actor_id.clone(), PlayerIdentity {
                    role_id: Some(color.into()),
                    team_id: Some(color.into()),
                });
            }
        }
        let phase = game.phase();
        let reenter_phase = phase.name == state.phase.name
            && phase.round_num == state.phase.round_num
            && phase.active_speaker_id != state.phase.active_speaker_id;
        state.phase = phase;
        state.data = encode(&game)?;
        Ok(ApplyActionOutput {
            state,
            events,
            reenter_phase,
        })
    }

    fn check_victory(&self, input: CheckVictoryInput) -> Result<Option<VictoryResult>, AbiError> {
        Ok(decode(input.state)?.result)
    }

    fn get_fallback_action(&self, input: FallbackActionInput) -> Result<Option<GameAction>, AbiError> {
        Ok(decode(input.state.data)?.fallback(&input.actor_id))
    }

    fn project_presentation(&self, input: ProjectPresentationInput) -> Result<Option<Presentation>, AbiError> {
        Ok(presentation::project(&input.step_events))
    }
}

export_plugin!(JunqiGame);
