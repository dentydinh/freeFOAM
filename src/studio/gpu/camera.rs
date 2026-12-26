


use glam::{Mat3, Mat4, Quat, Vec3, Vec4};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewPreset {
    Isometric,
    Front,
    Back,
    Left,
    Right,
    Top,
    Bottom,
}

impl ViewPreset {
    pub const ALL: [Self; 7] = [
        Self::Isometric,
        Self::Front,
        Self::Back,
        Self::Left,
        Self::Right,
        Self::Top,
        Self::Bottom,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Isometric => "Isometric",
            Self::Front => "Front (+X)",
            Self::Back => "Back (-X)",
            Self::Left => "Left (-Y)",
            Self::Right => "Right (+Y)",
            Self::Top => "Top (+Z)",
            Self::Bottom => "Bottom (-Z)",
        }
    }
}

fn quatFromEyeDir(eyeDir: Vec3, upHint: Vec3) -> Quat {
    let back = eyeDir.normalize_or_zero();
    let back = if back.length_squared() < 1e-6 {
        Vec3::new(0.6, 0.6, 0.5).normalize()
    } else {
        back
    };
    let mut right = upHint.cross(back);
    if right.length_squared() < 1e-6 {
        right = Vec3::Y.cross(back);
        if right.length_squared() < 1e-6 {
            right = Vec3::X.cross(back);
        }
    }
    let right = right.normalize();
    let up = back.cross(right).normalize();
    Quat::from_mat3(&Mat3::from_cols(right, up, back)).normalize()
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraSnapshot {
    pub target: Vec3,
    pub orientation: Quat,
    pub distance: f32,
    pub orthographic: bool,
}

#[derive(Debug, Clone, Default)]
pub struct CameraViewHistory {
    entries: Vec<CameraSnapshot>,
    cursor: usize,
}

impl CameraViewHistory {
    pub fn push(&mut self, snap: CameraSnapshot) {
        if self.cursor < self.entries.len() {
            if self.entries[self.cursor] == snap {
                return;
            }
            self.entries.truncate(self.cursor + 1);
        }
        self.entries.push(snap);
        if self.entries.len() > 32 {
            self.entries.remove(0);
        }
        self.cursor = self.entries.len().saturating_sub(1);
    }

    pub fn undo(&mut self, current: CameraSnapshot) -> Option<CameraSnapshot> {
        if self.entries.is_empty() {
            return None;
        }
        if self.cursor == self.entries.len() - 1 && self.entries[self.cursor] != current {
            self.push(current);
        }
        if self.cursor > 0 {
            self.cursor -= 1;
            self.entries.get(self.cursor).copied()
        } else {
            None
        }
    }

    pub fn redo(&mut self) -> Option<CameraSnapshot> {
        if self.cursor + 1 < self.entries.len() {
            self.cursor += 1;
            self.entries.get(self.cursor).copied()
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OrbitCamera {
    pub target: Vec3,


    pub orientation: Quat,

    pub yaw: f32,

    pub pitch: f32,
    pub distance: f32,
    pub fovYRad: f32,
    pub orthographic: bool,
}

impl Default for OrbitCamera {
    fn default() -> Self {
        let mut cam = Self {
            target: Vec3::ZERO,
            orientation: Quat::IDENTITY,
            yaw: 0.72,
            pitch: 0.44,
            distance: 4.5,
            fovYRad: 38.0_f32.to_radians(),
            orthographic: false,
        };
        cam.setFromEuler(0.72, 0.44);
        cam
    }
}

impl OrbitCamera {
    pub fn setFromEuler(&mut self, yaw: f32, pitch: f32) {
        let cp = pitch.cos();
        let sp = pitch.sin();
        let cy = yaw.cos();
        let sy = yaw.sin();
        let eyeDir = Vec3::new(cp * cy, cp * sy, sp);
        self.orientation = quatFromEyeDir(eyeDir, Vec3::Z);
        self.yaw = yaw;
        self.pitch = pitch;
    }

    fn syncEulerFromOrientation(&mut self) {
        let back = (self.orientation * Vec3::Z).normalize_or_zero();
        self.yaw = back.y.atan2(back.x);
        self.pitch = back.z.clamp(-1.0, 1.0).asin();
    }

    pub fn right(&self) -> Vec3 {
        (self.orientation * Vec3::X).normalize_or_zero()
    }

    pub fn up(&self) -> Vec3 {
        (self.orientation * Vec3::Y).normalize_or_zero()
    }

    pub fn back(&self) -> Vec3 {
        (self.orientation * Vec3::Z).normalize_or_zero()
    }

    pub fn eye(&self) -> Vec3 {
        self.target + self.back() * self.distance
    }

    pub fn viewHeightAtTarget(&self) -> f32 {
        2.0 * self.distance * (0.5 * self.fovYRad).tan()
    }

    pub fn snapshot(&self) -> CameraSnapshot {
        CameraSnapshot {
            target: self.target,
            orientation: self.orientation,
            distance: self.distance,
            orthographic: self.orthographic,
        }
    }

    pub fn applySnapshot(&mut self, s: CameraSnapshot) {
        self.target = s.target;
        self.orientation = s.orientation.normalize();
        self.distance = s.distance.clamp(1e-4, 1_000_000.0);
        self.orthographic = s.orthographic;
        self.syncEulerFromOrientation();
    }

    pub fn orbit(&mut self, dx: f32, dy: f32) {
        let sens = 0.0072;
        let camUp = self.up();
        let camRight = self.right();
        let qYaw = Quat::from_axis_angle(camUp, -dx * sens);
        let qPitch = Quat::from_axis_angle(camRight, -dy * sens);
        self.orientation = (qYaw * qPitch * self.orientation).normalize();
        self.syncEulerFromOrientation();
    }

    pub fn orbitAround(&mut self, pivot: Vec3, dx: f32, dy: f32) {
        let sens = 0.0072;
        let camUp = self.up();
        let camRight = self.right();
        let q = (Quat::from_axis_angle(camUp, -dx * sens)
            * Quat::from_axis_angle(camRight, -dy * sens))
            .normalize();
        self.target = pivot + q * (self.target - pivot);
        self.orientation = (q * self.orientation).normalize();
        self.syncEulerFromOrientation();
    }

    pub fn lookAtCompass(&mut self, origin: Vec3, yAxis: Vec3, zAxis: Vec3) {
        let z = zAxis.normalize_or_zero();
        if z.length_squared() < 1e-6 {
            return;
        }
        let up = yAxis.normalize_or_zero();
        let upHint = if up.length_squared() > 1e-6 { up } else { Vec3::Y };
        self.target = origin;
        self.orientation = quatFromEyeDir(z, upHint);
        self.syncEulerFromOrientation();
    }

    pub fn lookAtNormal(&mut self, center: Vec3, normal: Vec3, span: f32) {
        let mut n = normal.normalize_or_zero();
        if n.length_squared() < 1e-6 {
            return;
        }
        if n.dot(self.back()) < 0.0 {
            n = -n;
        }
        self.target = center;
        let upHint = if n.z.abs() > 0.92 { Vec3::Y } else { Vec3::Z };
        self.orientation = quatFromEyeDir(n, upHint);
        if span > 1e-4 {
            let radius = (span * 0.5).max(0.005);
            self.distance = ((radius / (0.5 * self.fovYRad).tan()) * 1.5).clamp(1e-4, 1_000_000.0);
        }
        self.syncEulerFromOrientation();
    }

    pub fn zoomToScreenRect(
        &mut self,
        rectMin: [f32; 2],
        rectMax: [f32; 2],
        vpMin: [f32; 2],
        vpSize: [f32; 2],
    ) {
        if vpSize[0] <= 1.0 || vpSize[1] <= 1.0 {
            return;
        }
        let rw = (rectMax[0] - rectMin[0]).abs();
        let rh = (rectMax[1] - rectMin[1]).abs();
        if rw < 6.0 || rh < 6.0 {
            return;
        }
        let centerScreen = [0.5 * (rectMin[0] + rectMax[0]), 0.5 * (rectMin[1] + rectMax[1])];
        if let Some(worldCenter) = self.rayIntersectTargetPlane(centerScreen, vpMin, vpSize) {
            self.target = worldCenter;
        }
        let frac = (rw / vpSize[0]).max(rh / vpSize[1]).clamp(0.05, 1.0);
        self.distance = (self.distance * frac).clamp(1e-4, 1_000_000.0);
    }

    pub fn pan(&mut self, dx: f32, dy: f32, viewportHeight: f32) {
        let scale = (2.0 * self.distance * (0.5 * self.fovYRad).tan()) / viewportHeight.max(1.0);
        let right = self.right();
        let up = self.up();
        self.target -= right * (dx * scale);
        self.target += up * (dy * scale);
    }

    pub fn zoom(&mut self, scrollDelta: f32) {
        let factor = (-scrollDelta * 0.0018).exp();
        self.distance = (self.distance * factor).clamp(1e-4, 1_000_000.0);
    }

    pub fn zoomFactor(&mut self, factor: f32) {
        if factor > 0.0 && factor.is_finite() {
            self.distance = (self.distance / factor).clamp(1e-4, 1_000_000.0);
        }
    }

    pub fn fitBbox(&mut self, min: [f32; 3], max: [f32; 3]) {
        let mn = Vec3::from(min);
        let mx = Vec3::from(max);
        self.target = (mn + mx) * 0.5;
        let radius = ((mx - mn).length() * 0.5).max(0.01);
        self.distance = (radius / (0.5 * self.fovYRad).tan()) * 1.45;
    }

    pub fn setPreset(&mut self, preset: ViewPreset) {
        self.orientation = match preset {
            ViewPreset::Isometric => quatFromEyeDir(Vec3::new(1.0, 1.0, 0.85), Vec3::Z),
            ViewPreset::Front => quatFromEyeDir(Vec3::X, Vec3::Z),
            ViewPreset::Back => quatFromEyeDir(-Vec3::X, Vec3::Z),
            ViewPreset::Right => quatFromEyeDir(Vec3::Y, Vec3::Z),
            ViewPreset::Left => quatFromEyeDir(-Vec3::Y, Vec3::Z),
            ViewPreset::Top => quatFromEyeDir(Vec3::Z, Vec3::Y),
            ViewPreset::Bottom => quatFromEyeDir(-Vec3::Z, -Vec3::Y),
        };
        self.syncEulerFromOrientation();
    }

    pub fn viewMatrix(&self) -> Mat4 {
        let eye = self.eye();
        let s = self.right();
        let u = self.up();
        let b = self.back();
        Mat4::from_cols(
            Vec4::new(s.x, u.x, b.x, 0.0),
            Vec4::new(s.y, u.y, b.y, 0.0),
            Vec4::new(s.z, u.z, b.z, 0.0),
            Vec4::new(-s.dot(eye), -u.dot(eye), -b.dot(eye), 1.0),
        )
    }

    pub fn buildPerspectiveReversedZ(fovYRad: f32, aspect: f32, near: f32) -> Mat4 {
        let f = 1.0 / (0.5 * fovYRad).tan();
        Mat4::from_cols(
            Vec4::new(f / aspect, 0.0, 0.0, 0.0),
            Vec4::new(0.0, f, 0.0, 0.0),
            Vec4::new(0.0, 0.0, 0.0, -1.0),
            Vec4::new(0.0, 0.0, near, 0.0),
        )
    }

    pub fn projMatrixReversedZ(&self, aspect: f32) -> Mat4 {
        let aspect = aspect.max(0.01);
        let near = (self.distance * 0.002).max(1e-4);
        if self.orthographic {
            let halfH = self.distance * (0.5 * self.fovYRad).tan();
            let halfW = halfH * aspect;
            let far = self.distance * 20.0 + 100.0;
            let rDepth = 1.0 / (far - near);
            Mat4::from_cols(
                Vec4::new(1.0 / halfW, 0.0, 0.0, 0.0),
                Vec4::new(0.0, 1.0 / halfH, 0.0, 0.0),
                Vec4::new(0.0, 0.0, rDepth, 0.0),
                Vec4::new(0.0, 0.0, far * rDepth, 1.0),
            )
        } else {
            Self::buildPerspectiveReversedZ(self.fovYRad, aspect, near)
        }
    }

    pub fn viewProjReversedZ(&self, aspect: f32) -> Mat4 {
        self.projMatrixReversedZ(aspect) * self.viewMatrix()
    }

    pub fn projectWithViewProj(
        worldPos: Vec3,
        viewProj: Mat4,
        vpMin: [f32; 2],
        vpSize: [f32; 2],
    ) -> Option<[f32; 2]> {
        const CLIP_W_EPS: f32 = 1e-5;
        const NDC_HALF: f32 = 0.5;
        let clip = viewProj * Vec4::new(worldPos.x, worldPos.y, worldPos.z, 1.0);
        if clip.w <= CLIP_W_EPS {
            return None;
        }
        let invW = 1.0 / clip.w;
        let ndcZ = clip.z * invW;
        if !(0.0..=1.0).contains(&ndcZ) {
            return None;
        }
        let ndcX = clip.x * invW;
        let ndcY = clip.y * invW;
        Some([
            vpMin[0] + (ndcX * NDC_HALF + NDC_HALF) * vpSize[0],
            vpMin[1] + (NDC_HALF - ndcY * NDC_HALF) * vpSize[1],
        ])
    }

    pub fn screenRay(
        &self,
        screenPos: [f32; 2],
        vpMin: [f32; 2],
        vpSize: [f32; 2],
    ) -> Option<(Vec3, Vec3)> {
        if vpSize[0] <= 1.0 || vpSize[1] <= 1.0 {
            return None;
        }
        let nx = ((screenPos[0] - vpMin[0]) / vpSize[0]) * 2.0 - 1.0;
        let ny = 1.0 - ((screenPos[1] - vpMin[1]) / vpSize[1]) * 2.0;
        let aspect = (vpSize[0] / vpSize[1]).max(1e-4);
        let halfH = self.distance * (0.5 * self.fovYRad).tan();
        let halfW = halfH * aspect;
        let right = self.right();
        let up = self.up();
        let forward = -self.back();
        if self.orthographic {
            let orig = self.eye() + right * (nx * halfW) + up * (ny * halfH);
            Some((orig, forward))
        } else {
            let eye = self.eye();
            let pointOnTargetPlane = self.target + right * (nx * halfW) + up * (ny * halfH);
            let dir = (pointOnTargetPlane - eye).normalize_or_zero();
            if dir.length_squared() < 1e-8 {
                None
            } else {
                Some((eye, dir))
            }
        }
    }

    pub fn rayIntersectTargetPlane(
        &self,
        screenPos: [f32; 2],
        vpMin: [f32; 2],
        vpSize: [f32; 2],
    ) -> Option<Vec3> {
        let (orig, dir) = self.screenRay(screenPos, vpMin, vpSize)?;
        let planeNormal = self.back();
        let denom = dir.dot(planeNormal);
        if denom.abs() < 1e-6 {
            return None;
        }
        let t = (self.target - orig).dot(planeNormal) / denom;
        if !t.is_finite() {
            return None;
        }
        Some(orig + dir * t)
    }

    pub fn projectWorldToScreen(
        &self,
        worldPos: Vec3,
        viewportRect: egui::Rect,
    ) -> Option<(egui::Pos2, f32)> {
        const MIN_HEIGHT_PX: f32 = 1.0;
        const MIN_ASPECT: f32 = 1e-4;
        let aspect = (viewportRect.width() / viewportRect.height().max(MIN_HEIGHT_PX)).max(MIN_ASPECT);
        let [sx, sy] = Self::projectWithViewProj(
            worldPos,
            self.viewProjReversedZ(aspect),
            [viewportRect.left(), viewportRect.top()],
            [viewportRect.width(), viewportRect.height()],
        )?;
        let dist = (worldPos - self.eye()).length();
        Some((egui::pos2(sx, sy), dist))
    }
}
