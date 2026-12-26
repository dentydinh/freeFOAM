use crate::ui::fonts;
use crate::ui::svgIcons::{SvgIcon, paintSvg};
use crate::ui::theme::{Tokens, withAlpha};
use crate::ui::uiKit::{self, UiDensity, UiMetrics};
use egui::{
    Color32, CornerRadius, Id, Order, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, pos2,
    vec2,
};
use std::sync::Arc;

#[derive(Debug, Clone)]
pub struct BcBadgeItem {
    pub id: u32,
    pub isMeshPatch: bool,
    pub name: String,
    pub roleId: String,
    pub roleLabel: String,
    pub color: Color32,
    pub anchorWorld: glam::Vec3,
    pub outwardNormal: glam::Vec3,
    pub flowDirWorld: Option<glam::Vec3>,
    pub selected: bool,
    pub summary: String,
}

#[derive(Default)]
pub struct BcBadgeEvents {
    pub clickedGroupId: Option<u32>,
    pub clickedMeshPatchId: Option<u32>,
    pub hoveredGroupId: Option<u32>,
}

#[derive(Clone)]
struct ProjectedBadge {
    itemIdx: usize,
    anchorScreen: Pos2,
    dist: f32,
    backFacing: bool,
    arrowDir2d: Option<egui::Vec2>,
    compact: bool,
    wasHovered: bool,
    alphaMul: f32,
    label: String,
    textCol: Color32,
    labelSize: egui::Vec2,
    iconSz: f32,
    pillW: f32,
    pillH: f32,
    baseCenter: Pos2,
    pillRect: Rect,
}

#[derive(Clone)]
struct BcBadgesLayoutCache {
    key: u64,
    badges: Arc<Vec<ProjectedBadge>>,
    drawOrder: Arc<Vec<usize>>,
}

fn fnvMixBytes(h: &mut u64, bytes: &[u8]) {
    for &b in bytes {
        *h ^= b as u64;
        *h = h.wrapping_mul(1099511628211);
    }
}

fn computeBadgesCacheKey(
    ctx: &egui::Context,
    viewportRect: Rect,
    tokens: Tokens,
    camera: &crate::gpu::camera::OrbitCamera,
    items: &[BcBadgeItem],
    clipPlanes: &[[f32; 4]],
    hideMeshBadges: bool,
    hideCadBadges: bool,
) -> u64 {
    let mut h: u64 = 14695981039346656037;
    let eye = camera.eye();
    for v in [
        eye.x, eye.y, eye.z,
        camera.target.x, camera.target.y, camera.target.z,
        camera.yaw, camera.pitch, camera.distance, camera.orientation.x, camera.orientation.y, camera.orientation.z, camera.orientation.w,
        viewportRect.min.x, viewportRect.min.y, viewportRect.max.x, viewportRect.max.y,
        ctx.pixels_per_point(),
    ] {
        fnvMixBytes(&mut h, &v.to_bits().to_le_bytes());
    }
    fnvMixBytes(&mut h, &[tokens.dark as u8, hideMeshBadges as u8, hideCadBadges as u8]);
    for p in clipPlanes {
        for c in p {
            fnvMixBytes(&mut h, &c.to_bits().to_le_bytes());
        }
    }
    fnvMixBytes(&mut h, &(items.len() as u64).to_le_bytes());
    for item in items {
        fnvMixBytes(&mut h, &item.id.to_le_bytes());
        let hoverId = Id::unique(("ff_bc_badge_hover", item.isMeshPatch, item.id));
        let wasHovered = ctx.data(|d| d.get_temp::<bool>(hoverId).unwrap_or(false));
        fnvMixBytes(&mut h, &[item.isMeshPatch as u8, item.selected as u8, wasHovered as u8]);
        fnvMixBytes(&mut h, item.name.as_bytes());
        fnvMixBytes(&mut h, item.roleId.as_bytes());
        for c in [
            item.anchorWorld.x, item.anchorWorld.y, item.anchorWorld.z,
            item.outwardNormal.x, item.outwardNormal.y, item.outwardNormal.z,
        ] {
            fnvMixBytes(&mut h, &c.to_bits().to_le_bytes());
        }
        if let Some(fd) = item.flowDirWorld {
            for c in [fd.x, fd.y, fd.z] {
                fnvMixBytes(&mut h, &c.to_bits().to_le_bytes());
            }
        }
    }
    h
}

pub fn showBcBadges(
    ctx: &egui::Context,
    viewportRect: Rect,
    tokens: Tokens,
    camera: &crate::gpu::camera::OrbitCamera,
    items: &[BcBadgeItem],
    clipPlanes: &[[f32; 4]],
    hideMeshBadges: bool,
    hideCadBadges: bool,
) -> BcBadgeEvents {
    let mut events = BcBadgeEvents::default();
    if items.is_empty() || viewportRect.width() <= 2.0 || viewportRect.height() <= 2.0 {
        return events;
    }

    let m = UiMetrics::forCtx(ctx, UiDensity::Inline);
    let badgeFont = fonts::semiboldId((m.fontSz * 0.86).max(9.5));
    let x = uiKit::uiUnit(12.0);
    let cacheId = Id::unique("ff_bc_badges_layout_cache");
    let cacheKey = computeBadgesCacheKey(
        ctx, viewportRect, tokens, camera, items, clipPlanes, hideMeshBadges, hideCadBadges,
    );
    let cachedHit = ctx
        .data(|d| d.get_temp::<BcBadgesLayoutCache>(cacheId))
        .filter(|c| c.key == cacheKey);

    if let Some(ref hit) = cachedHit
        && hit.badges.is_empty()
    {
        return events;
    }

    egui::Area::new(Id::unique("ff_bc_badges_overlay"))
        .order(Order::Background)
        .fixed_pos(viewportRect.min)
        .movable(false)
        .sense(Sense::hover())
        .show(ctx, |ui| {
            ui.set_clip_rect(viewportRect);
            let painter = ui.painter().with_clip_rect(viewportRect);

            let (badgesArc, drawOrderArc) = if let Some(hit) = cachedHit {
                (hit.badges, hit.drawOrder)
            } else {
                let cullRect = viewportRect.expand(10.0 * x);
                let eye = camera.eye();
                struct RawProjected {
                    itemIdx: usize,
                    anchorScreen: Pos2,
                    dist: f32,
                    backFacing: bool,
                    arrowDir2d: Option<egui::Vec2>,
                    wasHovered: bool,
                }
                let mut raw: Vec<RawProjected> = Vec::with_capacity(items.len());
                for (itemIdx, item) in items.iter().enumerate() {
                    if (item.isMeshPatch && hideMeshBadges) || (!item.isMeshPatch && hideCadBadges) {
                        continue;
                    }
                    let clipped = clipPlanes.iter().any(|p| {
                        item.anchorWorld.dot(glam::Vec3::new(p[0], p[1], p[2])) - p[3] > 0.0
                    });
                    if clipped {
                        continue;
                    }
                    let Some((anchorScreen, dist)) =
                        camera.projectWorldToScreen(item.anchorWorld, viewportRect)
                    else {
                        continue;
                    };
                    if !cullRect.contains(anchorScreen) {
                        continue;
                    }
                    let viewDir = (eye - item.anchorWorld).normalize_or_zero();
                    let backFacing = item.outwardNormal.dot(viewDir) < -0.05;
                    let arrowDir2d = if matches!(item.roleId.as_str(), "inlet" | "outlet")
                        && let Some(flowDir) = item.flowDirWorld
                    {
                        let dirN = flowDir.normalize_or_zero();
                        if dirN.length_squared() > 1e-6 {
                            let step = (dist * 0.05).max(0.01);
                            if let Some((tipScreen, _)) =
                                camera.projectWorldToScreen(item.anchorWorld + dirN * step, viewportRect)
                            {
                                let d2 = tipScreen - anchorScreen;
                                if d2.length_sq() > 1e-4 {
                                    Some(d2.normalized())
                                } else {
                                    None
                                }
                            } else {
                                None
                            }
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    let hoverId = Id::unique(("ff_bc_badge_hover", item.isMeshPatch, item.id));
                    let wasHovered = ctx.data(|d| d.get_temp::<bool>(hoverId).unwrap_or(false));
                    raw.push(RawProjected {
                        itemIdx,
                        anchorScreen,
                        dist,
                        backFacing,
                        arrowDir2d,
                        wasHovered,
                    });
                }

                let farDistThreshold = if raw.len() > 20 {
                    let mut dists: Vec<f32> = raw.iter().map(|r| r.dist).collect();
                    dists.sort_by(|a, b| a.total_cmp(b));
                    dists[dists.len() / 2]
                } else {
                    f32::INFINITY
                };
                let collapseFarWalls = raw.len() > 20;

                let mut badges: Vec<ProjectedBadge> = Vec::with_capacity(raw.len());
                for r in raw {
                    let item = &items[r.itemIdx];
                    let compact = collapseFarWalls
                        && !item.selected
                        && !r.wasHovered
                        && item.roleId.eq_ignore_ascii_case("wall")
                        && (r.backFacing || r.dist >= farDistThreshold);
                    let alphaMul = if item.selected || r.wasHovered {
                        1.0
                    } else if r.backFacing {
                        0.50
                    } else {
                        0.94
                    };
                    let textCol = scaleAlpha(tokens.textPrimary, alphaMul);
                    let displayName = if item.name.trim().is_empty() {
                        item.roleLabel.as_str()
                    } else {
                        item.name.as_str()
                    };
                    let labelSize = painter
                        .layout_no_wrap(displayName.to_string(), badgeFont.clone(), textCol)
                        .size();
                    let iconSz = (labelSize.y + 1.0).clamp(3.0 * x, 3.5 * x);
                    let pillH = (labelSize.y + 2.0 * x).max(5.0 * x);
                    let pillW = if compact {
                        pillH
                    } else {
                        iconSz + labelSize.x + 4.5 * x
                    };
                    let baseOffset = if let Some(u) = r.arrowDir2d {
                        u * (5.5 * x + 2.0 * x + pillH * 0.5 + x)
                    } else {
                        vec2(0.0, -(pillH * 0.5 + 2.5 * x))
                    };
                    let baseCenter = r.anchorScreen + baseOffset;
                    badges.push(ProjectedBadge {
                        itemIdx: r.itemIdx,
                        anchorScreen: r.anchorScreen,
                        dist: r.dist,
                        backFacing: r.backFacing,
                        arrowDir2d: r.arrowDir2d,
                        compact,
                        wasHovered: r.wasHovered,
                        alphaMul,
                        label: displayName.to_string(),
                        textCol,
                        labelSize,
                        iconSz,
                        pillW,
                        pillH,
                        baseCenter,
                        pillRect: Rect::from_center_size(baseCenter, vec2(pillW, pillH)),
                    });
                }

                let mut slotOrder: Vec<usize> = (0..badges.len()).collect();
                slotOrder.sort_by(|&a, &b| {
                    let ia = &items[badges[a].itemIdx];
                    let ib = &items[badges[b].itemIdx];
                    ib.selected
                        .cmp(&ia.selected)
                        .then(badges[a].backFacing.cmp(&badges[b].backFacing))
                        .then(badges[a].dist.total_cmp(&badges[b].dist))
                });

                let bounds = viewportRect.shrink(x);
                let mut placed: Vec<Rect> = Vec::with_capacity(badges.len());
                let slotDirs: [(f32, f32); 6] = [
                    (0.0, -1.0),
                    (0.0, 1.0),
                    (1.0, 0.0),
                    (-1.0, 0.0),
                    (1.0, -1.0),
                    (-1.0, -1.0),
                ];

                for &bi in &slotOrder {
                    let size = vec2(badges[bi].pillW, badges[bi].pillH);
                    let baseC = badges[bi].baseCenter;
                    let baseR = Rect::from_center_size(baseC, size);
                    let mut chosen = Rect::from_min_size(
                        uiKit::clampPopupRect(baseR.min, size, bounds, 0.0),
                        size,
                    );
                    if placed.iter().any(|r| r.intersects(chosen)) {
                        let stepBase = badges[bi].pillH + x;
                        let mut found = None;
                        'outer: for ring in 1..=3 {
                            let stepY = stepBase * ring as f32;
                            let stepX = (badges[bi].pillW * 0.5 + 1.5 * x) + (ring - 1) as f32 * stepBase;
                            for &(dx, dy) in &slotDirs {
                                let candCenter = pos2(baseC.x + dx * stepX, baseC.y + dy * stepY);
                                let candR = Rect::from_center_size(candCenter, size);
                                let cand = Rect::from_min_size(
                                    uiKit::clampPopupRect(candR.min, size, bounds, 0.0),
                                    size,
                                );
                                if !placed.iter().any(|r| r.intersects(cand)) {
                                    found = Some(cand);
                                    break 'outer;
                                }
                            }
                        }
                        if let Some(c) = found {
                            chosen = c;
                        }
                    }
                    placed.push(chosen.expand(x));
                    badges[bi].pillRect = chosen;
                }

                let mut drawOrder: Vec<usize> = (0..badges.len()).collect();
                drawOrder.sort_by(|&a, &b| {
                    let ia = &items[badges[a].itemIdx];
                    let ib = &items[badges[b].itemIdx];
                    ia.selected
                        .cmp(&ib.selected)
                        .then(badges[b].dist.total_cmp(&badges[a].dist))
                });

                let bArc = Arc::new(badges);
                let dArc = Arc::new(drawOrder);
                ctx.data_mut(|d| {
                    d.insert_temp(
                        cacheId,
                        BcBadgesLayoutCache {
                            key: cacheKey,
                            badges: Arc::clone(&bArc),
                            drawOrder: Arc::clone(&dArc),
                        },
                    );
                });
                (bArc, dArc)
            };
            let badges = badgesArc.as_slice();
            let drawOrder = drawOrderArc.as_slice();

            for &bi in drawOrder {
                let b = &badges[bi];
                let item = &items[b.itemIdx];
                let badgeId = Id::unique(("ff_bc_badge", item.isMeshPatch, item.id));
                let hoverId = Id::unique(("ff_bc_badge_hover", item.isMeshPatch, item.id));

                let resp = ui.interact(b.pillRect, badgeId, Sense::click());
                let hovered = resp.hovered();
                let effAlpha = if item.selected || hovered {
                    1.0
                } else {
                    b.alphaMul
                };

                let wasShifted = (b.pillRect.center() - b.baseCenter).length() > 1.5;
                if wasShifted || b.arrowDir2d.is_none() {
                    let edgePt = b.pillRect.clamp(b.anchorScreen);
                    if (edgePt - b.anchorScreen).length() > x {
                        let leaderCol = scaleAlpha(
                            if item.selected || hovered {
                                item.color
                            } else {
                                tokens.border
                            },
                            effAlpha,
                        );
                        painter.line_segment(
                            [b.anchorScreen, edgePt],
                            Stroke::new(1.0, leaderCol),
                        );
                    }
                }

                if let Some(u) = b.arrowDir2d {
                    let perp = vec2(-u.y, u.x);
                    let shaftEnd = b.anchorScreen + u * (5.5 * x);
                    let headBase = shaftEnd - u * 0.5;
                    let headTip = headBase + u * (2.0 * x);
                    let halfW = 3.0_f32;
                    let arrowCol = scaleAlpha(item.color, effAlpha);
                    let haloBase = crate::ui::theme::badgeHaloColor(tokens.dark, 13);
                    let haloCol = scaleAlpha(haloBase, effAlpha);

                    painter.line_segment(
                        [b.anchorScreen, shaftEnd],
                        Stroke::new(x, haloCol),
                    );
                    painter.add(Shape::convex_polygon(
                        vec![
                            headTip + u * 1.2,
                            headBase - u * 0.8 + perp * (halfW + 1.2),
                            headBase - u * 0.8 - perp * (halfW + 1.2),
                        ],
                        haloCol,
                        Stroke::NONE,
                    ));

                    painter.line_segment(
                        [b.anchorScreen, shaftEnd],
                        Stroke::new(2.2, arrowCol),
                    );
                    painter.add(Shape::convex_polygon(
                        vec![headTip, headBase + perp * halfW, headBase - perp * halfW],
                        arrowCol,
                        Stroke::NONE,
                    ));
                }

                let dotBase = crate::ui::theme::badgeHaloColor(tokens.dark, 14);
                let dotOutline = scaleAlpha(dotBase, effAlpha);
                painter.circle_filled(b.anchorScreen, x, dotOutline);
                painter.circle_filled(b.anchorScreen, 0.75 * x, scaleAlpha(item.color, effAlpha));

                let bgCol = scaleAlpha(tokens.hudBg, effAlpha);
                let borderCol = scaleAlpha(
                    if item.selected || hovered {
                        item.color
                    } else {
                        tokens.border
                    },
                    effAlpha,
                );
                let rounding = CornerRadius::same((b.pillH * 0.5).round().clamp(x, 255.0) as u8);

                painter.rect_filled(b.pillRect, rounding, bgCol);
                painter.rect_stroke(
                    b.pillRect,
                    rounding,
                    Stroke::new(1.0, borderCol),
                    StrokeKind::Inside,
                );

                let iconCol = scaleAlpha(item.color, effAlpha);
                let icon = roleSvgIcon(&item.roleId);
                let displayName = if item.name.trim().is_empty() {
                    item.roleLabel.as_str()
                } else {
                    item.name.as_str()
                };
                if b.compact {
                    let iconRect =
                        Rect::from_center_size(b.pillRect.center(), vec2(b.iconSz, b.iconSz));
                    paintSvg(&painter, iconRect, icon, iconCol);
                } else {
                    let iconRect = Rect::from_center_size(
                        pos2(
                            b.pillRect.left() + 1.5 * x + b.iconSz * 0.5,
                            b.pillRect.center().y,
                        ),
                        vec2(b.iconSz, b.iconSz),
                    );
                    paintSvg(&painter, iconRect, icon, iconCol);

                    let textCol = if (effAlpha - b.alphaMul).abs() > 1e-3 {
                        scaleAlpha(tokens.textPrimary, effAlpha)
                    } else {
                        b.textCol
                    };
                    let galley = painter.layout_no_wrap(
                        b.label.clone(),
                        badgeFont.clone(),
                        textCol,
                    );
                    let textPos = pos2(
                        b.pillRect.left() + 1.5 * x + b.iconSz + 1.5 * x,
                        b.pillRect.center().y - b.labelSize.y * 0.5,
                    );
                    painter.galley(textPos, galley, textCol);
                }

                let _ = (&item.summary, &item.roleLabel, &displayName);

                if resp.hovered() {
                    if !item.isMeshPatch {
                        events.hoveredGroupId = Some(item.id);
                    }
                    ctx.data_mut(|d| d.insert_temp(hoverId, true));
                } else if b.wasHovered {
                    ctx.data_mut(|d| d.remove::<bool>(hoverId));
                }

                if resp.clicked() {
                    if item.isMeshPatch {
                        events.clickedMeshPatchId = Some(item.id);
                    } else {
                        events.clickedGroupId = Some(item.id);
                    }
                }
            }
        });

    events
}

fn roleSvgIcon(roleId: &str) -> SvgIcon {
    match roleId {
        "inlet" => SvgIcon::Wind,
        "outlet" => SvgIcon::Upload,
        "wall" => SvgIcon::Enclosure,
        "symmetry" | "symmetryPlane" => SvgIcon::Split,
        "interface" | "cyclicAMI" | "cyclic" => SvgIcon::RefreshCw,
        "empty" | "wedge" => SvgIcon::Layers,
        _ => SvgIcon::Tag,
    }
}

fn scaleAlpha(color: Color32, factor: f32) -> Color32 {
    let a = (color.a() as f32 * factor).round().clamp(0.0, 255.0) as u8;
    withAlpha(color, a)
}
