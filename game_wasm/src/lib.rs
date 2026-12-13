mod basis;
mod linalg;
mod tower;
mod vector_items;

use linalg::Vec2;
use serde::{Deserialize, Serialize};
use tower::{MAP_COLUMNS, MAP_ID, MAP_ROWS};
use vector_items::VECTOR_ITEMS;
use wasm_bindgen::prelude::*;

const WIDTH: usize = 240;
const HEIGHT: usize = 160;
const BTN_UP: u8 = 1 << 0;
const BTN_DOWN: u8 = 1 << 1;
const BTN_LEFT: u8 = 1 << 2;
const BTN_RIGHT: u8 = 1 << 3;
const RIVER_COLUMN: usize = 12;
const BRIDGE_ROW: usize = 7;
const RIVER_WIDTH: usize = 3;
const BRIDGE_WIDTH: usize = 2;
const PLANK_WIDTH: i32 = 6;
const PLANK_COUNT: i32 = RIVER_WIDTH as i32 * 16 / PLANK_WIDTH;
const PLANK_INTERVAL: i32 = 4;
const PLANK_DROP_TICKS: i32 = 6;
const BRIDGE_BUILT_TICK: i32 = (PLANK_COUNT - 1) * PLANK_INTERVAL + PLANK_DROP_TICKS;
const BRIDGE_PLAQUE: &[u8; 72 * 18 * 4] = include_bytes!("../../assets/sprites/bridge-plaque.rgba");
const VALLEY: &[u8; 30 * 1024] = include_bytes!("../../assets/sprites/valley.rgba");
const SIGNPOST: &[u8; 64 * 33 * 4] = include_bytes!("../../assets/sprites/signpost.rgba");
const SIGNPOST_POS: (i32, i32) = (112, 75);
const BRIDGE_LANDING_X: f32 = (RIVER_COLUMN as f32 - 1.0) * 16.0;
const BRIDGE_Y: f32 = BRIDGE_ROW as f32 * 16.0;
const FOREST: &[u8; 27648] = include_bytes!("../../assets/sprites/forest.rgba");
const TREES: [(usize, usize); 11] = [
    (2, 2),
    (2, 3),
    (9, 2),
    (1, 9),
    (6, 11),
    (9, 12),
    (16, 3),
    (18, 4),
    (21, 4),
    (16, 12),
    (21, 13),
];
const ROCKS: [(usize, usize); 7] = [
    (2, 5),
    (8, 10),
    (9, 10),
    (17, 10),
    (20, 3),
    (21, 10),
    (6, 13),
];
const START: Vec2 = Vec2 { x: 32.0, y: 112.0 };
const MOSS_MONSTER_POSITIONS: [(i32, i32); 3] = [(64, 144), (272, 80), (288, 176)];
const PICKUP_POSITIONS: [(f32, f32); VECTOR_ITEMS.len()] =
    [(48.0, 96.0), (96.0, 112.0), (128.0, 128.0), (160.0, 112.0)];

// 0 = Rumput, 1 = Dinding, 2 = Lantai Es
const MAP: [[u8; 15]; 10] = [
    [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1],
    [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1],
    [1, 0, 0, 2, 2, 2, 2, 2, 0, 0, 0, 0, 0, 0, 1],
    [1, 0, 0, 2, 2, 2, 2, 2, 0, 0, 1, 1, 0, 0, 1],
    [1, 0, 0, 2, 2, 2, 2, 2, 0, 0, 0, 0, 0, 0, 1],
    [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1],
    [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1],
    [1, 0, 0, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1],
    [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1],
    [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1],
];

#[allow(dead_code)]
#[derive(Serialize, Deserialize)]
pub struct SaveState {
    pub pos_x: f32,
    pub pos_y: f32,
    pub map_id: String,
}

#[derive(Serialize)]
struct InventoryItem {
    id: usize,
    label: &'static str,
    x: f32,
    y: f32,
}

#[wasm_bindgen]
pub struct GameEngine {
    buffer: Vec<u8>,
    player_pos: Vec2,
    player_vel: Vec2,
    second: bool,
    animation_tick: u32,
    facing: usize,
    sprites_enabled: bool,
    input_mask: u8,
    inventory_mask: u8,
    bridge_open: bool,
    bridge_build_tick: i32,
}

#[wasm_bindgen]
impl GameEngine {
    #[wasm_bindgen(constructor)]
    pub fn new(pos_x: f32, pos_y: f32, bridge_open: Option<bool>) -> Self {
        let bridge_open = bridge_open.unwrap_or(false);
        let player_pos = if !bridge_open && pos_x + 13.9 >= RIVER_COLUMN as f32 * 16.0 {
            Vec2::new(BRIDGE_LANDING_X, BRIDGE_Y)
        } else {
            Vec2::new(pos_x, pos_y)
        };
        let mut engine = Self {
            buffer: vec![0; WIDTH * HEIGHT * 4],
            player_pos,
            player_vel: Vec2::new(0.0, 0.0),
            second: false,
            animation_tick: 0,
            facing: 0,
            sprites_enabled: false,
            input_mask: 0,
            inventory_mask: 0,
            bridge_open,
            bridge_build_tick: if bridge_open { BRIDGE_BUILT_TICK } else { 0 },
        };
        if !engine.player_pos.x.is_finite()
            || !engine.player_pos.y.is_finite()
            || engine.hits_wall(engine.player_pos.x, engine.player_pos.y)
        {
            engine.player_pos = START;
        }
        engine.render();
        engine
    }

    pub fn set_input(&mut self, mask: u8) {
        self.input_mask = mask;
    }

    pub fn set_sprites_enabled(&mut self, enabled: bool) {
        self.sprites_enabled = enabled;
        self.render();
    }

    pub fn near_signpost(&self) -> bool {
        if self.second {
            return false;
        }
        let (x, y) = SIGNPOST_POS;
        let center = self.player_pos.add(Vec2::new(8.0, 8.0));
        (center.x - (x + 32) as f32).abs() <= 34.0 && (center.y - (y + 33) as f32).abs() <= 18.0
    }

    pub fn get_buffer_ptr(&self) -> *const u8 {
        self.buffer.as_ptr()
    }

    pub fn get_pos_x(&self) -> f32 {
        self.player_pos.x
    }

    pub fn get_pos_y(&self) -> f32 {
        self.player_pos.y
    }

    pub fn load_inventory(&mut self, ids: &[u8]) {
        for &id in ids {
            if usize::from(id) < VECTOR_ITEMS.len() {
                self.inventory_mask |= 1 << id;
            }
        }
        self.render();
    }

    pub fn inventory_mask(&self) -> u8 {
        self.inventory_mask
    }

    pub fn inventory_json(&self) -> String {
        let items: Vec<_> = VECTOR_ITEMS
            .iter()
            .enumerate()
            .filter(|(id, _)| self.inventory_mask & (1 << id) != 0)
            .map(|(id, &(label, x, y))| InventoryItem { id, label, x, y })
            .collect();
        serde_json::to_string(&items).expect("Katalog vektor harus bisa diserialisasi")
    }

    pub fn bridge_open(&self) -> bool {
        self.bridge_open
    }

    pub fn map_id(&self) -> String {
        if self.second { tower::GROVE } else { MAP_ID }.to_owned()
    }

    pub fn resume_grove(&mut self, x: f32, y: f32) {
        if !self.bridge_open {
            return;
        }
        self.second = true;
        self.player_vel = Vec2::new(0.0, 0.0);
        self.player_pos = if x.is_finite() && y.is_finite() && !self.hits_wall(x, y) {
            Vec2::new(x, y)
        } else {
            Vec2::new(32.0, 192.0)
        };
        self.render();
    }

    pub fn at_crystal(&self) -> bool {
        self.second
            && (self.player_pos.x - 336.0).abs() < 12.0
            && (self.player_pos.y - 32.0).abs() < 12.0
    }

    pub fn near_bridge(&self) -> bool {
        let center = self.player_pos.add(Vec2::new(8.0, 8.0));
        (center.x - (RIVER_COLUMN as f32 * 16.0 + 8.0)).abs() <= 24.0
            && (BRIDGE_Y - 4.0..=BRIDGE_Y + (BRIDGE_WIDTH * 16) as f32 + 4.0).contains(&center.y)
    }

    pub fn basis_is_valid(&self, first: u8, second: u8) -> bool {
        self.owned_basis(first, second)
            .is_some_and(|(a, b)| basis::spans_plane(a, b))
    }

    pub fn try_open_bridge(&mut self, first: u8, second: u8, c1: f32, c2: f32) -> bool {
        if self.bridge_open || !self.near_bridge() {
            return false;
        }
        let Some((a, b)) = self.owned_basis(first, second) else {
            return false;
        };
        let Some(expected) = basis::coordinates_in_basis(a, b, Vec2::new(4.0, 2.0)) else {
            return false;
        };
        if (c1 - expected.x).abs() <= 1e-4 && (c2 - expected.y).abs() <= 1e-4 {
            self.bridge_open = true;
            self.render();
            return true;
        }
        false
    }

    fn owned_basis(&self, first: u8, second: u8) -> Option<(Vec2, Vec2)> {
        let &(_, ax, ay) = VECTOR_ITEMS.get(usize::from(first))?;
        let &(_, bx, by) = VECTOR_ITEMS.get(usize::from(second))?;
        let selected = (1 << first) | (1 << second);
        if first == second || self.inventory_mask & selected != selected {
            return None;
        }
        Some((Vec2::new(ax, ay), Vec2::new(bx, by)))
    }

    pub fn update(&mut self) {
        if self.bridge_open && self.bridge_build_tick < BRIDGE_BUILT_TICK {
            self.bridge_build_tick += 1;
        }
        let mut input = Vec2::new(0.0, 0.0);
        if self.input_mask & BTN_UP != 0 {
            input.y -= 1.0;
        }
        if self.input_mask & BTN_DOWN != 0 {
            input.y += 1.0;
        }
        if self.input_mask & BTN_LEFT != 0 {
            input.x -= 1.0;
        }
        if self.input_mask & BTN_RIGHT != 0 {
            input.x += 1.0;
        }

        if input.x != 0.0 && input.y != 0.0 {
            input = input.scale(std::f32::consts::FRAC_1_SQRT_2);
        }
        let tile = self.tile_at(self.player_pos.x + 8.0, self.player_pos.y + 8.0);
        if tile == 2 {
            if input.x != 0.0 || input.y != 0.0 {
                let target = input.scale(1.6);
                self.player_vel = self.player_vel.add(target.sub(self.player_vel).scale(0.1));
            }
        } else {
            self.player_vel = input.scale(1.5);
        }

        let mut next = self.player_pos.add(self.player_vel);
        if self.hits_wall(next.x, self.player_pos.y) {
            self.player_vel.x = 0.0;
            next.x = self.player_pos.x;
        }
        if self.hits_wall(next.x, next.y) {
            self.player_vel.y = 0.0;
            next.y = self.player_pos.y;
        }
        self.animation_tick = self.animation_tick.wrapping_add(1);
        if next.x != self.player_pos.x {
            self.facing = if next.x < self.player_pos.x { 2 } else { 3 };
        } else if next.y != self.player_pos.y {
            self.facing = usize::from(next.y < self.player_pos.y);
        }
        self.player_pos = next;
        if self.second {
            self.render();
            return;
        }
        if self.bridge_open
            && self.bridge_build_tick >= BRIDGE_BUILT_TICK
            && (next.x - 304.0).abs() <= 10.0
            && (next.y - 112.0).abs() <= 12.0
        {
            self.resume_grove(32.0, 192.0);
            return;
        }
        for (id, &(x, y)) in PICKUP_POSITIONS.iter().enumerate() {
            if (self.player_pos.x - x).abs() <= 9.0 && (self.player_pos.y - y).abs() <= 9.0 {
                self.inventory_mask |= 1 << id;
            }
        }
        self.render();
    }

    fn tile_at(&self, px: f32, py: f32) -> u8 {
        let tx = (px.floor() as i32).div_euclid(16) as usize;
        let ty = (py.floor() as i32).div_euclid(16) as usize;
        self.map_tile(tx, ty)
    }

    fn map_tile(&self, tx: usize, ty: usize) -> u8 {
        if tx == 0 || ty == 0 || tx >= MAP_COLUMNS - 1 || ty >= MAP_ROWS - 1 {
            return 1;
        }
        if self.second {
            return match (tx, ty) {
                (5, 4..=14) | (15, 5..=14) | (19, 1..=8) => 1,
                (10, 1..=10) | (6..=8, 7) | (16..=17, 8) => 5,
                (11..=14, 7..=9) | (6..=9, 2..=3) => 2,
                (2, 3) | (3, 8) | (13, 12) | (17, 2) | (21, 12) => 5,
                _ => 0,
            };
        }
        if TREES.contains(&(tx, ty)) {
            return 5;
        }
        if ROCKS.contains(&(tx, ty)) {
            return 1;
        }
        if (RIVER_COLUMN..RIVER_COLUMN + RIVER_WIDTH).contains(&tx) {
            return if (BRIDGE_ROW..BRIDGE_ROW + BRIDGE_WIDTH).contains(&ty) {
                4
            } else {
                3
            };
        }
        if tx < 14 && ty < 9 {
            return MAP[ty][tx];
        }
        0
    }

    fn is_solid(&self, px: f32, py: f32) -> bool {
        match self.tile_at(px, py) {
            1 | 3 | 5 => true,
            4 => !self.bridge_open,
            _ => false,
        }
    }

    fn hits_wall(&self, x: f32, y: f32) -> bool {
        let min_x = x + 2.0;
        let max_x = x + 13.9;
        let min_y = y + 2.0;
        let max_y = y + 13.9;
        let overlaps = |left: i32, top: i32, w: i32, h: i32| {
            max_x >= left as f32
                && min_x < (left + w) as f32
                && max_y >= top as f32
                && min_y < (top + h) as f32
        };
        if !self.second {
            let (sx, sy) = SIGNPOST_POS;
            if overlaps(sx, sy - 17, 64, 50)
                || MOSS_MONSTER_POSITIONS
                    .iter()
                    .any(|&(mx, my)| overlaps(mx, my, 16, 16))
            {
                return true;
            }
        }
        self.is_solid(min_x, min_y)
            || self.is_solid(max_x, min_y)
            || self.is_solid(min_x, max_y)
            || self.is_solid(max_x, max_y)
    }

    fn draw_rect(&mut self, x: i32, y: i32, w: i32, h: i32, rgba: [u8; 4]) {
        for dy in 0..h {
            for dx in 0..w {
                let (px, py) = (x + dx, y + dy);
                if px >= 0 && px < WIDTH as i32 && py >= 0 && py < HEIGHT as i32 {
                    let idx = ((py as usize) * WIDTH + (px as usize)) * 4;
                    self.buffer[idx..idx + 4].copy_from_slice(&rgba);
                }
            }
        }
    }

    fn draw_sprite(&mut self, x: i32, y: i32, width: usize, pixels: &[u8]) {
        for (index, rgba) in pixels.chunks_exact(4).enumerate() {
            let px = x + (index % width) as i32;
            let py = y + (index / width) as i32;
            if rgba[3] != 0 && (0..WIDTH as i32).contains(&px) && (0..HEIGHT as i32).contains(&py) {
                let offset = (py as usize * WIDTH + px as usize) * 4;
                self.buffer[offset..offset + 4].copy_from_slice(rgba);
            }
        }
    }

    fn draw_bridge(&mut self, camera_x: i32, camera_y: i32) {
        let left = RIVER_COLUMN as i32 * 16 - camera_x;
        let top = BRIDGE_ROW as i32 * 16 - camera_y;
        let height = BRIDGE_WIDTH as i32 * 16;
        // The bank posts mark the crossing even before any boards are laid.
        for x in [left - 3, left + PLANK_COUNT * PLANK_WIDTH] {
            for y in [top, top + height - 4] {
                self.draw_rect(x, y, 3, 4, [102, 64, 47, 255]);
            }
        }
        if !self.bridge_open {
            return;
        }
        for plank in 0..PLANK_COUNT {
            let age = self.bridge_build_tick - plank * PLANK_INTERVAL;
            if age < 0 {
                break;
            }
            let x = left + plank * PLANK_WIDTH;
            let y = top - (PLANK_DROP_TICKS - age).max(0);
            self.draw_rect(x, y, PLANK_WIDTH, height, [110, 71, 46, 255]);
            self.draw_rect(x, y, PLANK_WIDTH - 1, height - 1, [199, 150, 84, 255]);
            self.draw_rect(x, y, PLANK_WIDTH - 1, 1, [232, 188, 117, 255]);
            for nail_y in [y + 3, y + height - 4] {
                self.draw_rect(x + 2, nail_y, 1, 1, [81, 61, 53, 255]);
            }
        }
    }

    // Vertical strip of 16x16 RGBA frames in valley.png.
    fn draw_frame(&mut self, x: i32, y: i32, index: usize) {
        let offset = index * 1024;
        self.draw_sprite(x, y, 16, &VALLEY[offset..offset + 1024]);
    }

    fn render(&mut self) {
        let tick = self.animation_tick as usize;
        let (camera_x, camera_y) = self.camera();
        let left = camera_x as usize / 16;
        let top = camera_y as usize / 16;
        for ty in top..(camera_y as usize + HEIGHT).div_ceil(16) {
            for tx in left..(camera_x as usize + WIDTH).div_ceil(16) {
                let tile = self.map_tile(tx, ty);
                if matches!(tile, 1 | 5) {
                    let x = tx as i32 * 16 - camera_x;
                    let y = ty as i32 * 16 - camera_y;
                    self.draw_frame(x, y, 20);
                    let offset = if tile == 5 { 1024 } else { 0 };
                    self.draw_sprite(x, y, 16, &FOREST[offset..offset + 1024]);
                    continue;
                }
                if self.sprites_enabled {
                    let variant = (tx * 37 + ty * 53 + tx * ty * 7) % 13;
                    let frame = match tile {
                        2 => 25,
                        3 | 4 => 26 + (tick / 15 + ty) % 4,
                        _ => 20 + if variant <= 3 { variant } else { 0 },
                    };
                    let x = tx as i32 * 16 - camera_x;
                    let y = ty as i32 * 16 - camera_y;
                    self.draw_frame(x, y, frame);
                    continue;
                }
                let c = match tile {
                    1 => [45, 90, 55, 255],
                    2 => [165, 225, 250, 255],
                    3 | 4 => [42, 128, 185, 255],
                    _ => [130, 200, 100, 255],
                };
                self.draw_rect(
                    tx as i32 * 16 - camera_x,
                    ty as i32 * 16 - camera_y,
                    16,
                    16,
                    c,
                );
            }
        }
        if self.second {
            let bob = ((tick / 12) % 3) as i32;
            self.draw_sprite(336 - camera_x, 32 - camera_y - bob, 16, &FOREST[26624..]);
            self.draw_player(camera_x, camera_y, tick);
            return;
        }
        self.draw_bridge(camera_x, camera_y);
        if self.bridge_open && self.bridge_build_tick >= BRIDGE_BUILT_TICK {
            let offset = 2048 + (tick / 6 % 8) * 3072;
            self.draw_sprite(
                300 - camera_x,
                96 - camera_y,
                24,
                &FOREST[offset..offset + 3072],
            );
        }
        let (x, y) = SIGNPOST_POS;
        self.draw_sprite(x - camera_x - 4, y - camera_y - 17, 72, BRIDGE_PLAQUE);
        self.draw_sprite(x - camera_x, y - camera_y, 64, SIGNPOST);
        for (x, y) in MOSS_MONSTER_POSITIONS {
            let (x, y) = (x - camera_x, y - camera_y);
            if self.sprites_enabled {
                self.draw_frame(x, y, 16 + (tick / 14) % 4);
            } else {
                self.draw_rect(x + 2, y + 2, 12, 12, [66, 52, 96, 255]);
            }
        }
        for (id, &(x, y)) in PICKUP_POSITIONS.iter().enumerate() {
            if self.inventory_mask & (1 << id) == 0 {
                let (x, y) = (x as i32 - camera_x, y as i32 - camera_y);
                self.draw_rect(x + 4, y + 4, 8, 8, [94, 56, 137, 255]);
                self.draw_rect(x + 6, y + 6, 4, 4, [248, 219, 128, 255]);
            }
        }
        self.draw_player(camera_x, camera_y, tick);
    }

    fn draw_player(&mut self, camera_x: i32, camera_y: i32, tick: usize) {
        let x = self.player_pos.x as i32 - camera_x;
        let y = self.player_pos.y as i32 - camera_y;
        if self.sprites_enabled {
            let moving = self.player_vel.x != 0.0 || self.player_vel.y != 0.0;
            let step = if moving { (tick / 7) % 4 } else { 0 };
            let breath = i32::from(!moving && tick % 90 < 30);
            self.draw_frame(x, y - breath, self.facing * 4 + step);
        } else {
            self.draw_rect(x + 2, y + 2, 12, 12, [225, 55, 55, 255]);
        }
    }

    fn camera(&self) -> (i32, i32) {
        let x = (self.player_pos.x as i32 + 8 - WIDTH as i32 / 2)
            .clamp(0, (MAP_COLUMNS * 16).saturating_sub(WIDTH) as i32);
        let y = (self.player_pos.y as i32 + 8 - HEIGHT as i32 / 2)
            .clamp(0, (MAP_ROWS * 16).saturating_sub(HEIGHT) as i32);
        (x, y)
    }
}

#[cfg(test)]
mod bridge_tests {
    use super::*;

    #[test]
    fn invalid_selections_and_non_finite_coefficients_keep_bridge_closed() {
        let mut game = GameEngine::new(BRIDGE_LANDING_X, BRIDGE_Y, None);
        game.load_inventory(&[0, 1, 2, 3]);
        for (first, second) in [(0, 1), (1, 0), (2, 2), (3, 3)] {
            assert!(!game.basis_is_valid(first, second));
            assert!(!game.try_open_bridge(first, second, 3.0, 1.0));
            assert!(!game.bridge_open());
        }
        for invalid in VECTOR_ITEMS.len() as u8..=u8::MAX {
            assert!(!game.basis_is_valid(invalid, 3));
            assert!(!game.basis_is_valid(2, invalid));
            assert!(!game.try_open_bridge(invalid, 3, 3.0, 1.0));
            assert!(!game.try_open_bridge(2, invalid, 3.0, 1.0));
            assert!(!game.bridge_open());
        }
        for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, f32::MAX] {
            assert!(!game.try_open_bridge(2, 3, value, 1.0));
            assert!(!game.try_open_bridge(2, 3, 3.0, value));
            assert!(!game.bridge_open());
        }
        // Toleransi koefisien tetap 1e-4 sesuai perilaku game sebelumnya.
        assert!(!game.try_open_bridge(2, 3, 3.0 + 2e-4, 1.0));
        assert!(!game.try_open_bridge(2, 3, 3.0, 1.0 - 2e-4));
        assert!(game.try_open_bridge(2, 3, 3.0 + 5e-5, 1.0 - 5e-5));
    }

    #[test]
    fn inventory_loading_is_additive_idempotent_and_keeps_json_contract() {
        let mut game = GameEngine::new(BRIDGE_LANDING_X, BRIDGE_Y, None);
        assert_eq!(game.inventory_mask(), 0);
        assert_eq!(game.inventory_json(), "[]");
        assert!(!game.basis_is_valid(2, 3));
        game.load_inventory(&[3, 3, 4, 8, 255]);
        game.load_inventory(&[]);
        assert_eq!(game.inventory_mask(), 8);
        assert!(!game.basis_is_valid(2, 3));
        assert!(!game.try_open_bridge(2, 3, 3.0, 1.0));
        game.load_inventory(&[2, 3, 2]);
        assert_eq!(game.inventory_mask(), 12);
        assert!(game.basis_is_valid(2, 3));
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&game.inventory_json()).unwrap(),
            serde_json::json!([
                {"id": 2, "label": "C", "x": 1.0, "y": 1.0},
                {"id": 3, "label": "D", "x": 1.0, "y": -1.0}
            ])
        );
    }

    #[test]
    fn reversed_basis_opens_bridge_once_and_restores_a_crossable_save() {
        let mut game = GameEngine::new(BRIDGE_LANDING_X, BRIDGE_Y, None);
        game.load_inventory(&[2, 3]);
        game.set_input(BTN_RIGHT);
        for _ in 0..20 {
            game.update();
        }
        assert!(!game.bridge_open());
        assert!(game.get_pos_x() < RIVER_COLUMN as f32 * 16.0);
        assert!(!game.try_open_bridge(3, 2, 3.0, 1.0));
        assert!(game.try_open_bridge(3, 2, 1.0, 3.0));
        assert!(!game.try_open_bridge(3, 2, 1.0, 3.0));
        for _ in 0..60 {
            game.update();
        }
        assert!(game.get_pos_x() > (RIVER_COLUMN + RIVER_WIDTH) as f32 * 16.0);
        assert_eq!(game.bridge_build_tick, BRIDGE_BUILT_TICK);

        let mut resumed =
            GameEngine::new(game.get_pos_x(), game.get_pos_y(), Some(game.bridge_open()));
        resumed.load_inventory(&[2, 3]);
        assert!(resumed.bridge_open());
        assert_eq!(resumed.player_pos, game.player_pos);
        assert_eq!(resumed.inventory_json(), game.inventory_json());
        assert_eq!(resumed.bridge_build_tick, BRIDGE_BUILT_TICK);
        assert!(!resumed.hits_wall(208.0, BRIDGE_Y));
    }

    #[test]
    fn bridge_requires_collected_vectors_and_correct_coordinates() {
        let mut game = GameEngine::new(48.0, 96.0, None);
        for &(x, y) in &PICKUP_POSITIONS {
            assert!(!game.hits_wall(x, y), "Item terhalang pada ({x}, {y})");
        }
        game.update();
        assert_eq!(game.inventory_mask(), 1);
        let (c_id, d_id) = (2u8, 3u8);
        let (_, cx, cy) = VECTOR_ITEMS[usize::from(c_id)];
        let (_, dx, dy) = VECTOR_ITEMS[usize::from(d_id)];
        let target = Vec2::new(4.0, 2.0);
        let coords =
            basis::coordinates_in_basis(Vec2::new(cx, cy), Vec2::new(dx, dy), target).unwrap();
        assert!((coords.x * cx + coords.y * dx - target.x).abs() <= 1e-4);
        assert!((coords.x * cy + coords.y * dy - target.y).abs() <= 1e-4);

        game.player_pos = Vec2::new(BRIDGE_LANDING_X, BRIDGE_Y);
        game.load_inventory(&[1, c_id, 255]);
        assert!(!game.try_open_bridge(c_id, d_id, coords.x, coords.y));
        game.load_inventory(&[d_id]);
        assert_eq!(game.inventory_mask(), 15);
        game.player_pos = Vec2::new(48.0, 96.0);
        assert!(!game.try_open_bridge(c_id, d_id, coords.x, coords.y));

        game.player_pos = Vec2::new(BRIDGE_LANDING_X, BRIDGE_Y);
        assert!(game.hits_wall(184.0, BRIDGE_Y));
        assert!(!game.basis_is_valid(0, 1));
        assert!(game.basis_is_valid(c_id, d_id));
        assert!(!game.try_open_bridge(c_id, d_id, coords.x + 1.0, coords.y));
        assert!(!game.try_open_bridge(c_id, d_id, coords.x, coords.y + 1.0));
        assert!(!game.bridge_open());
        assert!(game.try_open_bridge(c_id, d_id, coords.x, coords.y));
        assert!(game.bridge_open());
        assert!(!game.hits_wall(184.0, BRIDGE_Y));
        assert!(game.hits_wall(184.0, BRIDGE_Y - 16.0));
        for row in 0..BRIDGE_WIDTH {
            for column in RIVER_COLUMN..RIVER_COLUMN + RIVER_WIDTH {
                assert!(!game.hits_wall((column * 16) as f32, BRIDGE_Y + (row * 16) as f32));
            }
        }
        assert!(game.hits_wall(216.0, BRIDGE_Y + (BRIDGE_WIDTH * 16) as f32));
        let resumed = GameEngine::new(208.0, BRIDGE_Y + 16.0, Some(true));
        assert_eq!(resumed.player_pos, Vec2::new(208.0, BRIDGE_Y + 16.0));
    }

    #[test]
    fn monsters_block_player_on_walkable_tiles() {
        let game = GameEngine::new(32.0, 112.0, None);
        for (x, y) in MOSS_MONSTER_POSITIONS {
            let (x, y) = (x as f32, y as f32);
            assert!(!game.is_solid(x, y));
            assert!(game.hits_wall(x, y));
            assert!(!PICKUP_POSITIONS.contains(&(x, y)));
        }
    }

    #[test]
    fn obstacles_portal_and_grove_route() {
        let mut g = GameEngine::new(304.0, 112.0, Some(true));
        g.set_sprites_enabled(true);
        assert!(g.hits_wall(128.0, 80.0));
        assert!(g.hits_wall(32.0, 32.0));
        assert!(g.hits_wall(32.0, 80.0));
        g.update();
        assert_eq!(g.map_id(), tower::GROVE);
        let mut seen = std::collections::HashSet::new();
        let mut todo = vec![(2, 12)];
        while let Some((x, y)) = todo.pop() {
            if !seen.insert((x, y)) || g.hits_wall((x * 16) as f32, (y * 16) as f32) {
                continue;
            }
            if (x, y) == (21, 2) {
                g.resume_grove(336.0, 32.0);
                assert!(g.at_crystal());
                return;
            }
            todo.extend([(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)]);
        }
        panic!("Kristal tidak terjangkau");
    }
}
