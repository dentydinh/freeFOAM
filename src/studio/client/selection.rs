use crate::cadToolState::{CompassUcs, OsnapConfig, SketchEntity2D, SnapHit, SnapKind, arc3PtParams};
use crate::gpu::camera::OrbitCamera;
use freeFOAMProtocol::PhysicsSchemaRegistry;
use freeFOAMProtocol::{
    CadmChunk, FaceSignature, NamedPatchGroup, PatchBc, PatchInfo, PatchRole,
};
use glam::{DVec3, Mat4, Vec3};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoxSelMode {
    Window,
    Crossing,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoxSel {
    pub min: [f32; 2],
    pub max: [f32; 2],
    pub mode: BoxSelMode,
}

impl BoxSel {
    pub fn fromDrag(start: [f32; 2], end: [f32; 2]) -> Self {
        let mode = if end[0] >= start[0] {
            BoxSelMode::Window
        } else {
            BoxSelMode::Crossing
        };
        Self {
            min: [start[0].min(end[0]), start[1].min(end[1])],
            max: [start[0].max(end[0]), start[1].max(end[1])],
            mode,
        }
    }

    pub fn containsPoint(&self, p: [f32; 2]) -> bool {
        p[0] >= self.min[0]
            && p[0] <= self.max[0]
            && p[1] >= self.min[1]
            && p[1] <= self.max[1]
    }

    pub fn intersectsRect(&self, rmin: [f32; 2], rmax: [f32; 2]) -> bool {
        rmax[0] >= self.min[0]
            && rmin[0] <= self.max[0]
            && rmax[1] >= self.min[1]
            && rmin[1] <= self.max[1]
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FacesSizing {
    pub bmin: DVec3,
    pub bmax: DVec3,
    pub size: DVec3,
    pub areaM2: f64,
    pub deqM: f64,
}

#[derive(Debug, Clone, Copy)]
pub struct TopoEdgeSeg {
    pub bodyId: u32,
    pub edgeId: u32,
    pub a: [f32; 3],
    pub b: [f32; 3],
    pub faceIdA: u32,
    pub faceIdB: u32,
}

#[derive(Debug, Clone, Copy)]
pub struct TopoVertex {
    pub bodyId: u32,
    pub pos: [f32; 3],
    pub faceId: u32,
}

#[derive(Debug, Clone)]
pub enum MeasureResult {
    SingleFace {
        faceId: u32,
        areaM2: f64,
        centroid: [f32; 3],
        normal: [f32; 3],
    },
    SingleEdge {
        a: [f32; 3],
        b: [f32; 3],
        length: f64,
    },
    PointToPoint {
        a: [f32; 3],
        b: [f32; 3],
        distance: f64,
        delta: [f64; 3],
    },
    FaceToFace {
        faceA: u32,
        faceB: u32,
        pointA: [f32; 3],
        pointB: [f32; 3],
        distance: f64,
        delta: [f64; 3],
        angleDeg: f64,
    },
}

#[derive(Debug, Clone)]
pub struct ProbeHit {
    pub worldPos: [f32; 3],
    pub faceId: u32,
    pub label: String,
    pub areaM2: f64,
    pub isMeshPatch: bool,
}

#[derive(Debug, Clone, Default)]
pub struct SceneTopologyCache {
    pub faceCentroids: HashMap<u32, [f32; 3]>,
    pub faceNormals: HashMap<u32, [f32; 3]>,
    pub faceAreas: HashMap<u32, f64>,
    pub faceBboxes: HashMap<u32, ([f32; 3], [f32; 3])>,
    pub faceTris: HashMap<u32, Vec<[Vec3; 3]>>,
    pub faceAdjacency: HashMap<u32, Vec<u32>>,
    pub faceBody: HashMap<u32, u32>,
    pub faceTags: HashMap<u32, u64>,
    pub edgeSegments: Vec<TopoEdgeSeg>,
    pub cornerVertices: Vec<TopoVertex>,
    pub domainCenter: [f32; 3],
}

use freeFOAMGpu::quantizePos;

fn canonicalEdge(a: [i64; 3], b: [i64; 3]) -> ([i64; 3], [i64; 3]) {
    if a <= b { (a, b) } else { (b, a) }
}

const TRI_DEGEN_EPS: f32 = 1e-6;
const TRI_EDGE_REL_EPS: f32 = 1e-5;

fn segmentIntersectsBox(a: [f32; 2], b: [f32; 2], bmin: [f32; 2], bmax: [f32; 2]) -> bool {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let mut t0 = 0.0_f32;
    let mut t1 = 1.0_f32;
    let checks = [
        (-dx, a[0] - bmin[0]),
        (dx, bmax[0] - a[0]),
        (-dy, a[1] - bmin[1]),
        (dy, bmax[1] - a[1]),
    ];
    for (p, q) in checks {
        if p == 0.0 {
            if q < 0.0 {
                return false;
            }
        } else {
            let r = q / p;
            if p < 0.0 {
                if r > t1 {
                    return false;
                }
                if r > t0 {
                    t0 = r;
                }
            } else {
                if r < t0 {
                    return false;
                }
                if r < t1 {
                    t1 = r;
                }
            }
        }
    }
    t0 <= t1
}

fn edgeCross2d(a: [f32; 2], b: [f32; 2], p: [f32; 2]) -> f32 {
    (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
}

fn pointInTri2d(p: [f32; 2], a: [f32; 2], b: [f32; 2], c: [f32; 2]) -> bool {
    let area2 = edgeCross2d(a, b, c).abs();
    if area2 <= TRI_DEGEN_EPS {
        return false;
    }
    let eps = area2 * TRI_EDGE_REL_EPS;
    let c0 = edgeCross2d(a, b, p);
    let c1 = edgeCross2d(b, c, p);
    let c2 = edgeCross2d(c, a, p);
    let hasNeg = c0 < -eps || c1 < -eps || c2 < -eps;
    let hasPos = c0 > eps || c1 > eps || c2 > eps;
    !(hasNeg && hasPos)
}

fn triIntersectsBox2d(tri: [[f32; 2]; 3], boxSel: &BoxSel) -> bool {
    let tmin = [
        tri[0][0].min(tri[1][0]).min(tri[2][0]),
        tri[0][1].min(tri[1][1]).min(tri[2][1]),
    ];
    let tmax = [
        tri[0][0].max(tri[1][0]).max(tri[2][0]),
        tri[0][1].max(tri[1][1]).max(tri[2][1]),
    ];
    if !boxSel.intersectsRect(tmin, tmax) {
        return false;
    }
    if tri.iter().any(|&p| boxSel.containsPoint(p)) {
        return true;
    }
    for (a, b) in [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])] {
        if segmentIntersectsBox(a, b, boxSel.min, boxSel.max) {
            return true;
        }
    }
    let corners = [
        [boxSel.min[0], boxSel.min[1]],
        [boxSel.max[0], boxSel.min[1]],
        [boxSel.max[0], boxSel.max[1]],
        [boxSel.min[0], boxSel.max[1]],
    ];
    corners
        .into_iter()
        .any(|c| pointInTri2d(c, tri[0], tri[1], tri[2]))
}

impl SceneTopologyCache {
    pub fn computeFacesSizing(&self, faceIds: &[u32]) -> Option<FacesSizing> {
        let mut bmin = DVec3::splat(f64::INFINITY);
        let mut bmax = DVec3::splat(f64::NEG_INFINITY);
        let mut areaM2 = 0.0_f64;
        let mut found = false;
        for fid in faceIds {
            if let Some(&(mn, mx)) = self.faceBboxes.get(fid) {
                bmin = bmin.min(DVec3::new(mn[0] as f64, mn[1] as f64, mn[2] as f64));
                bmax = bmax.max(DVec3::new(mx[0] as f64, mx[1] as f64, mx[2] as f64));
                found = true;
            }
            if let Some(&a) = self.faceAreas.get(fid) {
                areaM2 += a.max(0.0);
                found = true;
            }
        }
        if !found {
            return None;
        }
        if !bmin.x.is_finite() || !bmax.x.is_finite() {
            bmin = DVec3::ZERO;
            bmax = DVec3::ZERO;
        }
        let size = (bmax - bmin).max(DVec3::ZERO);
        let deqM = (4.0 * areaM2.max(0.0) / std::f64::consts::PI).sqrt();
        Some(FacesSizing {
            bmin,
            bmax,
            size,
            areaM2,
            deqM,
        })
    }

    pub fn clear(&mut self) {
        self.faceCentroids.clear();
        self.faceNormals.clear();
        self.faceAreas.clear();
        self.faceBboxes.clear();
        self.faceTris.clear();
        self.faceAdjacency.clear();
        self.faceBody.clear();
        self.faceTags.clear();
        self.edgeSegments.clear();
        self.cornerVertices.clear();
        self.domainCenter = [0.0; 3];
    }

    pub fn removeBody(&mut self, bodyId: u32) {
        self.edgeSegments.retain(|e| e.bodyId != bodyId);
        self.cornerVertices.retain(|v| v.bodyId != bodyId);
        let removed: HashSet<u32> = self
            .faceBody
            .iter()
            .filter_map(|(&fid, &bid)| (bid == bodyId).then_some(fid))
            .collect();
        if removed.is_empty() {
            return;
        }
        for fid in &removed {
            self.faceCentroids.remove(fid);
            self.faceNormals.remove(fid);
            self.faceAreas.remove(fid);
            self.faceBboxes.remove(fid);
            self.faceTris.remove(fid);
            self.faceAdjacency.remove(fid);
            self.faceBody.remove(fid);
            self.faceTags.remove(fid);
        }
        for neighbors in self.faceAdjacency.values_mut() {
            neighbors.retain(|n| !removed.contains(n));
        }
        self.recomputeDomainCenter();
    }

    fn recomputeDomainCenter(&mut self) {
        if self.faceCentroids.is_empty() {
            self.domainCenter = [0.0; 3];
            return;
        }
        let mut sum = DVec3::ZERO;
        for c in self.faceCentroids.values() {
            sum += DVec3::new(c[0] as f64, c[1] as f64, c[2] as f64);
        }
        let inv = 1.0 / self.faceCentroids.len() as f64;
        let avg = sum * inv;
        self.domainCenter = [avg.x as f32, avg.y as f32, avg.z as f32];
    }

    pub fn ingestCadmChunk(&mut self, chunk: &CadmChunk, bodyId: u32, faceIdOffset: u32) {
        self.ingestIndexedMesh(
            &chunk.positions,
            &chunk.indices,
            chunk.triNumOrChunkFaces(faceIdOffset),
            bodyId,
            true,
        );
        self.ingestCadmFaceTags(chunk, faceIdOffset);
        self.ingestCadmEdgesAndVertices(chunk, bodyId, faceIdOffset);
    }

    fn ingestCadmFaceTags(&mut self, chunk: &CadmChunk, faceIdOffset: u32) {
        for (idx, &tag) in chunk.faceTags.iter().enumerate() {
            if tag != 0 {
                let fid = (idx as u32 + 1).saturating_add(faceIdOffset);
                self.faceTags.insert(fid, tag);
            }
        }
    }

    fn ingestCadmEdgesAndVertices(&mut self, chunk: &CadmChunk, bodyId: u32, faceIdOffset: u32) {
        self.edgeSegments.retain(|e| e.bodyId != bodyId);
        self.cornerVertices.retain(|v| v.bodyId != bodyId);
        let Some(ref edges) = chunk.edgeIndices else {
            return;
        };
        let mut posFaces: HashMap<[i64; 3], Vec<u32>> = HashMap::new();
        for (t, tri) in chunk.indices.chunks_exact(3).enumerate() {
            let fid = chunk
                .triFaceIds
                .as_ref()
                .and_then(|v| v.get(t).copied())
                .unwrap_or(1)
                .max(1)
                .saturating_add(faceIdOffset);
            for &vi in tri {
                let idx = vi as usize;
                if idx * 3 + 2 < chunk.positions.len() {
                    let qp = quantizePos([
                        chunk.positions[idx * 3],
                        chunk.positions[idx * 3 + 1],
                        chunk.positions[idx * 3 + 2],
                    ]);
                    let list = posFaces.entry(qp).or_default();
                    if !list.contains(&fid) {
                        list.push(fid);
                    }
                }
            }
        }
        let mut vertDirs: HashMap<[i64; 3], ([f32; 3], u32, Vec<Vec3>)> = HashMap::new();
        for (segIdx, pair) in edges.chunks_exact(2).enumerate() {
            let ia = pair[0] as usize;
            let ib = pair[1] as usize;
            if ia * 3 + 2 >= chunk.positions.len() || ib * 3 + 2 >= chunk.positions.len() {
                continue;
            }
            let pa = [chunk.positions[ia * 3], chunk.positions[ia * 3 + 1], chunk.positions[ia * 3 + 2]];
            let pb = [chunk.positions[ib * 3], chunk.positions[ib * 3 + 1], chunk.positions[ib * 3 + 2]];
            let qa = quantizePos(pa);
            let qb = quantizePos(pb);
            if qa == qb {
                continue;
            }
            let mut shared = [0u32; 2];
            let mut n = 0usize;
            if let (Some(la), Some(lb)) = (posFaces.get(&qa), posFaces.get(&qb)) {
                for &fa in la {
                    if lb.contains(&fa) {
                        shared[n] = fa;
                        n += 1;
                        if n == 2 {
                            break;
                        }
                    }
                }
            }
            let faceIdA = if shared[0] != 0 {
                shared[0]
            } else {
                posFaces.get(&qa).and_then(|l| l.first().copied()).unwrap_or(0)
            };
            let faceIdB = shared[1];
            let edgeId = chunk.edgeIds.get(segIdx).copied().unwrap_or(0);
            self.edgeSegments.push(TopoEdgeSeg {
                bodyId,
                edgeId,
                a: pa,
                b: pb,
                faceIdA,
                faceIdB,
            });
            let dir = (Vec3::from(pb) - Vec3::from(pa)).normalize_or_zero();
            if dir.length_squared() > 0.5 {
                vertDirs.entry(qa).or_insert_with(|| (pa, faceIdA, Vec::new())).2.push(dir);
                vertDirs.entry(qb).or_insert_with(|| (pb, faceIdA, Vec::new())).2.push(-dir);
            }
        }
        for (_, (pos, faceId, dirs)) in vertDirs {
            let isCorner = if dirs.len() != 2 {
                true
            } else {
                dirs[0].dot(dirs[1]).clamp(-1.0, 1.0) > -0.94
            };
            if isCorner {
                self.cornerVertices.push(TopoVertex { bodyId, pos, faceId });
            }
        }
    }

    pub fn buildPatchesForBody(&self, bodyId: u32, triCounts: &BTreeMap<u32, usize>) -> Vec<PatchInfo> {
        triCounts
            .iter()
            .map(|(&faceId, &triCount)| PatchInfo {
                faceId,
                bodyId,
                name: format!("face_{faceId}"),
                role: PatchRole::Wall,
                color: PatchRole::Wall.defaultRgba(),
                visible: true,
                suppressed: false,
                isNamedPatch: false,
                triCount,
                areaM2: *self.faceAreas.get(&faceId).unwrap_or(&0.0),
                bc: PatchBc::default(),
            })
            .collect()
    }

    pub fn ingestCadmChunkAndExtractPatches(
        &mut self,
        chunk: &CadmChunk,
        bodyId: u32,
        faceIdOffset: u32,
    ) -> Vec<PatchInfo> {
        let triCounts = self.ingestIndexedMesh(
            &chunk.positions,
            &chunk.indices,
            chunk.triNumOrChunkFaces(faceIdOffset),
            bodyId,
            true,
        );
        self.ingestCadmFaceTags(chunk, faceIdOffset);
        self.ingestCadmEdgesAndVertices(chunk, bodyId, faceIdOffset);
        self.buildPatchesForBody(bodyId, &triCounts)
    }

    fn ingestIndexedMesh(
        &mut self,
        pos: &[f32],
        indices: &[u32],
        faceLookup: FaceIdLookup<'_>,
        bodyId: u32,
        keepTrisAndAdjacency: bool,
    ) -> BTreeMap<u32, usize> {
        if self.faceBody.values().any(|&b| b == bodyId) {
            self.removeBody(bodyId);
        }

        struct FaceAccum {
            areaSum: f64,
            weightedCentroid: DVec3,
            unweightedCentroid: DVec3,
            triCount: usize,
            weightedNormal: DVec3,
            bmin: Vec3,
            bmax: Vec3,
            tris: Vec<[Vec3; 3]>,
        }

        let triCount = indices.len() / 3;
        let mut accums: HashMap<u32, FaceAccum> = HashMap::with_capacity(64);
        let mut edgeFaces: HashMap<([i64; 3], [i64; 3]), (u32, u32)> =
            HashMap::with_capacity(triCount.min(262_144));
        let mut edgeOverflow: Vec<(u32, u32)> = Vec::new();
        let mut triCounts: BTreeMap<u32, usize> = BTreeMap::new();

        for t in 0..triCount {
            let i0 = indices[t * 3] as usize;
            let i1 = indices[t * 3 + 1] as usize;
            let i2 = indices[t * 3 + 2] as usize;
            if i0 * 3 + 2 >= pos.len() || i1 * 3 + 2 >= pos.len() || i2 * 3 + 2 >= pos.len() {
                continue;
            }
            let Some(fid) = faceLookup.faceIdForTri(t, i0) else {
                continue;
            };
            *triCounts.entry(fid).or_insert(0) += 1;

            let v0 = Vec3::new(pos[i0 * 3], pos[i0 * 3 + 1], pos[i0 * 3 + 2]);
            let v1 = Vec3::new(pos[i1 * 3], pos[i1 * 3 + 1], pos[i1 * 3 + 2]);
            let v2 = Vec3::new(pos[i2 * 3], pos[i2 * 3 + 1], pos[i2 * 3 + 2]);

            let p0 = v0.as_dvec3();
            let p1 = v1.as_dvec3();
            let p2 = v2.as_dvec3();

            let halfCross = (p1 - p0).cross(p2 - p0) * 0.5;
            let area = halfCross.length();
            let triCentroid = (p0 + p1 + p2) / 3.0;

            let entry = accums.entry(fid).or_insert_with(|| FaceAccum {
                areaSum: 0.0,
                weightedCentroid: DVec3::ZERO,
                unweightedCentroid: DVec3::ZERO,
                triCount: 0,
                weightedNormal: DVec3::ZERO,
                bmin: Vec3::splat(f32::INFINITY),
                bmax: Vec3::splat(f32::NEG_INFINITY),
                tris: Vec::new(),
            });
            entry.areaSum += area;
            entry.weightedCentroid += triCentroid * area;
            entry.unweightedCentroid += triCentroid;
            entry.triCount += 1;
            entry.weightedNormal += halfCross;
            entry.bmin = entry.bmin.min(v0).min(v1).min(v2);
            entry.bmax = entry.bmax.max(v0).max(v1).max(v2);

            if keepTrisAndAdjacency {
                entry.tris.push([v0, v1, v2]);
                let q0 = quantizePos(v0.to_array());
                let q1 = quantizePos(v1.to_array());
                let q2 = quantizePos(v2.to_array());
                for (qa, qb) in [(q0, q1), (q1, q2), (q2, q0)] {
                    if qa == qb {
                        continue;
                    }
                    let key = canonicalEdge(qa, qb);
                    match edgeFaces.get_mut(&key) {
                        None => {
                            edgeFaces.insert(key, (fid, u32::MAX));
                        }
                        Some(pair) => {
                            if pair.0 != fid {
                                if pair.1 == u32::MAX {
                                    pair.1 = fid;
                                } else if pair.1 != fid {
                                    edgeOverflow.push((pair.0, fid));
                                    edgeOverflow.push((pair.1, fid));
                                }
                            }
                        }
                    }
                }
            }
        }

        for (fid, acc) in accums {
            let centroid = if acc.areaSum > 1e-24 {
                acc.weightedCentroid / acc.areaSum
            } else if acc.triCount > 0 {
                acc.unweightedCentroid / acc.triCount as f64
            } else {
                DVec3::ZERO
            };
            let normal = if acc.weightedNormal.length_squared() > 1e-24 {
                acc.weightedNormal.normalize()
            } else {
                DVec3::Z
            };
            self.faceAreas.insert(fid, acc.areaSum);
            self.faceCentroids.insert(fid, centroid.as_vec3().to_array());
            self.faceNormals.insert(fid, normal.as_vec3().to_array());
            self.faceBboxes.insert(fid, (acc.bmin.to_array(), acc.bmax.to_array()));
            if keepTrisAndAdjacency {
                self.faceTris.insert(fid, acc.tris);
            }
            self.faceBody.insert(fid, bodyId);
            self.faceAdjacency.entry(fid).or_default();
        }

        if keepTrisAndAdjacency {
            for (a, b) in edgeFaces.into_values() {
                if b == u32::MAX || a == b {
                    continue;
                }
                let adjA = self.faceAdjacency.entry(a).or_default();
                if !adjA.contains(&b) {
                    adjA.push(b);
                }
                let adjB = self.faceAdjacency.entry(b).or_default();
                if !adjB.contains(&a) {
                    adjB.push(a);
                }
            }
            for (a, b) in edgeOverflow {
                if a == b {
                    continue;
                }
                let adjA = self.faceAdjacency.entry(a).or_default();
                if !adjA.contains(&b) {
                    adjA.push(b);
                }
                let adjB = self.faceAdjacency.entry(b).or_default();
                if !adjB.contains(&a) {
                    adjB.push(a);
                }
            }
        }

        self.recomputeDomainCenter();
        triCounts
    }

    pub fn signatureForFace(&self, faceId: u32) -> Option<FaceSignature> {
        Some(FaceSignature {
            areaM2: *self.faceAreas.get(&faceId)?,
            centroid: *self.faceCentroids.get(&faceId)?,
            normal: *self.faceNormals.get(&faceId)?,
            persistentTag: self.faceTags.get(&faceId).copied().unwrap_or(0),
        })
    }

    pub fn groupCentroidAndOutwardNormal(
        &self,
        faceIds: &[u32],
    ) -> Option<([f32; 3], [f32; 3], f64)> {
        let mut totalArea = 0.0_f64;
        let mut weightedCentroid = DVec3::ZERO;
        let mut unweightedCentroid = DVec3::ZERO;
        let mut weightedNormal = DVec3::ZERO;
        let mut unweightedNormal = DVec3::ZERO;
        let mut count = 0usize;

        for &fid in faceIds {
            let (Some(&c), Some(&n), Some(&a)) = (
                self.faceCentroids.get(&fid),
                self.faceNormals.get(&fid),
                self.faceAreas.get(&fid),
            ) else {
                continue;
            };
            let cv = DVec3::new(c[0] as f64, c[1] as f64, c[2] as f64);
            let nv = DVec3::new(n[0] as f64, n[1] as f64, n[2] as f64);
            totalArea += a;
            weightedCentroid += cv * a;
            unweightedCentroid += cv;
            weightedNormal += nv * a;
            unweightedNormal += nv;
            count += 1;
        }

        if count == 0 {
            return None;
        }

        let centroid = if totalArea > 1e-24 {
            weightedCentroid / totalArea
        } else {
            unweightedCentroid / count as f64
        };
        let mut normal = if weightedNormal.length_squared() > 1e-24 {
            weightedNormal.normalize()
        } else if unweightedNormal.length_squared() > 1e-24 {
            unweightedNormal.normalize()
        } else {
            DVec3::Z
        };

        let center = DVec3::new(
            self.domainCenter[0] as f64,
            self.domainCenter[1] as f64,
            self.domainCenter[2] as f64,
        );
        let outward = centroid - center;
        if outward.length_squared() > 1e-12 && normal.dot(outward.normalize()) < -0.1 {
            normal = -normal;
        }

        Some((
            [centroid.x as f32, centroid.y as f32, centroid.z as f32],
            [normal.x as f32, normal.y as f32, normal.z as f32],
            totalArea,
        ))
    }

    pub fn selectByAngle(
        &self,
        seeds: &BTreeSet<u32>,
        maxAngleDeg: f32,
        connectedOnly: bool,
        allowed: &BTreeSet<u32>,
    ) -> BTreeSet<u32> {
        let mut selected = BTreeSet::new();
        let mut queue = VecDeque::new();

        for &seed in seeds {
            if allowed.contains(&seed)
                && self.faceNormals.contains_key(&seed)
                && selected.insert(seed)
            {
                queue.push_back(seed);
            }
        }

        let mut bodyAllowed: HashMap<u32, Vec<u32>> = HashMap::new();
        if !connectedOnly {
            for &fid in allowed {
                if let Some(&bid) = self.faceBody.get(&fid) {
                    bodyAllowed.entry(bid).or_default().push(fid);
                }
            }
        }

        while let Some(cur) = queue.pop_front() {
            let Some(&nCurRaw) = self.faceNormals.get(&cur) else {
                continue;
            };
            let nCur = Vec3::from(nCurRaw).normalize_or_zero();

            if connectedOnly {
                let Some(neighbors) = self.faceAdjacency.get(&cur) else {
                    continue;
                };
                for &next in neighbors {
                    if !allowed.contains(&next) || selected.contains(&next) {
                        continue;
                    }
                    if let Some(&nNextRaw) = self.faceNormals.get(&next) {
                        let nNext = Vec3::from(nNextRaw).normalize_or_zero();
                        let angleDeg = nCur.dot(nNext).clamp(-1.0, 1.0).acos().to_degrees();
                        if angleDeg <= maxAngleDeg && selected.insert(next) {
                            queue.push_back(next);
                        }
                    }
                }
            } else if let Some(&bid) = self.faceBody.get(&cur)
                && let Some(candidates) = bodyAllowed.get(&bid)
            {
                for &next in candidates {
                    if selected.contains(&next) {
                        continue;
                    }
                    if let Some(&nNextRaw) = self.faceNormals.get(&next) {
                        let nNext = Vec3::from(nNextRaw).normalize_or_zero();
                        let angleDeg = nCur.dot(nNext).clamp(-1.0, 1.0).acos().to_degrees();
                        if angleDeg <= maxAngleDeg && selected.insert(next) {
                            queue.push_back(next);
                        }
                    }
                }
            }
        }

        selected
    }

    pub fn growSelection(
        &self,
        selected: &BTreeSet<u32>,
        allowed: &BTreeSet<u32>,
    ) -> BTreeSet<u32> {
        let mut out = selected.clone();
        for &fid in selected {
            if let Some(neighbors) = self.faceAdjacency.get(&fid) {
                for &n in neighbors {
                    if allowed.contains(&n) {
                        out.insert(n);
                    }
                }
            }
        }
        out
    }

    pub fn shrinkSelection(&self, selected: &BTreeSet<u32>) -> BTreeSet<u32> {
        if selected.is_empty() {
            return BTreeSet::new();
        }
        let mut out = BTreeSet::new();
        for &fid in selected {
            let hasOutsideNeighbor = self
                .faceAdjacency
                .get(&fid)
                .is_some_and(|neighbors| neighbors.iter().any(|n| !selected.contains(n)));
            if !hasOutsideNeighbor {
                out.insert(fid);
            }
        }
        if out.is_empty() {
            selected.clone()
        } else {
            out
        }
    }

    pub fn selectBodyFaces(&self, seedFace: u32, allowed: &BTreeSet<u32>) -> BTreeSet<u32> {
        let Some(&targetBody) = self.faceBody.get(&seedFace) else {
            return BTreeSet::from([seedFace]);
        };
        let mut out = BTreeSet::new();
        for (&fid, &bid) in &self.faceBody {
            if bid == targetBody && allowed.contains(&fid) {
                out.insert(fid);
            }
        }
        if out.is_empty() {
            out.insert(seedFace);
        }
        out
    }

    pub fn seedAndBoundFloodFill(
        &self,
        seedFace: u32,
        boundFaces: &BTreeSet<u32>,
        allowed: &BTreeSet<u32>,
    ) -> (BTreeSet<u32>, bool) {
        if !allowed.contains(&seedFace) || boundFaces.contains(&seedFace) {
            return (BTreeSet::new(), false);
        }
        let mut visited = BTreeSet::new();
        let mut q = VecDeque::new();
        visited.insert(seedFace);
        q.push_back(seedFace);
        while let Some(cur) = q.pop_front() {
            if let Some(neighbors) = self.faceAdjacency.get(&cur) {
                for &n in neighbors {
                    if !visited.contains(&n) && allowed.contains(&n) && !boundFaces.contains(&n) {
                        visited.insert(n);
                        q.push_back(n);
                    }
                }
            }
        }
        let bodyFaces = self.selectBodyFaces(seedFace, allowed);
        let nonBoundTotal = bodyFaces.difference(boundFaces).count().max(1);
        let leak = boundFaces.is_empty() || visited.len() * 100 >= nonBoundTotal * 95;
        (visited, leak)
    }

    pub fn powerSelectTangent(
        &self,
        seedFace: u32,
        maxAngleDeg: f32,
        allowed: &BTreeSet<u32>,
    ) -> BTreeSet<u32> {
        if !allowed.contains(&seedFace) {
            return BTreeSet::new();
        }
        let cosThresh = maxAngleDeg.clamp(0.5, 89.0).to_radians().cos();
        let mut visited = BTreeSet::new();
        let mut q = VecDeque::new();
        visited.insert(seedFace);
        q.push_back(seedFace);
        while let Some(cur) = q.pop_front() {
            let Some(&nCurRaw) = self.faceNormals.get(&cur) else {
                continue;
            };
            let nCur = Vec3::from(nCurRaw).normalize_or_zero();
            if let Some(neighbors) = self.faceAdjacency.get(&cur) {
                for &n in neighbors {
                    if visited.contains(&n) || !allowed.contains(&n) {
                        continue;
                    }
                    if let Some(&nNbrRaw) = self.faceNormals.get(&n) {
                        let nNbr = Vec3::from(nNbrRaw).normalize_or_zero();
                        if nCur.dot(nNbr) >= cosThresh {
                            visited.insert(n);
                            q.push_back(n);
                        }
                    }
                }
            }
        }
        visited
    }

    pub fn isPointClipped(p: [f32; 3], sectionPlanes: &[[f32; 4]]) -> bool {
        for sp in sectionPlanes {
            if p[0] * sp[0] + p[1] * sp[1] + p[2] * sp[2] - sp[3] > 1e-4 {
                return true;
            }
        }
        false
    }

    pub fn rayDepthPeel(
        &self,
        rayOrigin: [f32; 3],
        rayDir: [f32; 3],
        allowed: &BTreeSet<u32>,
        sectionPlanes: &[[f32; 4]],
    ) -> Vec<u32> {
        let dir = Vec3::from(rayDir);
        let lenSq = dir.length_squared();
        if lenSq < 1e-24 {
            return Vec::new();
        }
        let d = dir.normalize();
        let orig = Vec3::from(rayOrigin);
        let dArr = d.to_array();

        let mut hits: Vec<(f32, u32)> = Vec::new();
        for &fid in allowed {
            let Some(&(bmin, bmax)) = self.faceBboxes.get(&fid) else {
                continue;
            };
            let mut tmin = f32::NEG_INFINITY;
            let mut tmax = f32::INFINITY;
            let mut missed = false;
            for k in 0..3 {
                if dArr[k].abs() < 1e-12 {
                    if rayOrigin[k] < bmin[k] || rayOrigin[k] > bmax[k] {
                        missed = true;
                        break;
                    }
                } else {
                    let inv = 1.0 / dArr[k];
                    let t1 = (bmin[k] - rayOrigin[k]) * inv;
                    let t2 = (bmax[k] - rayOrigin[k]) * inv;
                    tmin = tmin.max(t1.min(t2));
                    tmax = tmax.min(t1.max(t2));
                }
            }
            if missed || tmax < tmin.max(0.0) {
                continue;
            }
            if let Some(tris) = self.faceTris.get(&fid) && !tris.is_empty() {
                let mut bestFaceT: Option<f32> = None;
                for tri in tris {
                    let e1 = tri[1] - tri[0];
                    let e2 = tri[2] - tri[0];
                    let h = d.cross(e2);
                    let a = e1.dot(h);
                    if a.abs() < 1e-10 {
                        continue;
                    }
                    let f = 1.0 / a;
                    let s = orig - tri[0];
                    let u = f * s.dot(h);
                    if !(0.0..=1.0).contains(&u) {
                        continue;
                    }
                    let q = s.cross(e1);
                    let v = f * d.dot(q);
                    if v < 0.0 || u + v > 1.0 {
                        continue;
                    }
                    let t = f * e2.dot(q);
                    if t > 1e-6 {
                        let hp = (orig + d * t).to_array();
                        if !Self::isPointClipped(hp, sectionPlanes) && bestFaceT.is_none_or(|bt| t < bt) {
                            bestFaceT = Some(t);
                        }
                    }
                }
                if let Some(t) = bestFaceT {
                    hits.push((t, fid));
                }
            } else {
                let t = tmin.max(0.0);
                let hp = (orig + d * t).to_array();
                if !Self::isPointClipped(hp, sectionPlanes) {
                    hits.push((t, fid));
                }
            }
        }

        hits.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        hits.into_iter().map(|(_, fid)| fid).collect()
    }

    pub fn rayHitPoint(
        &self,
        rayOrigin: [f32; 3],
        rayDir: [f32; 3],
        allowed: &BTreeSet<u32>,
        sectionPlanes: &[[f32; 4]],
    ) -> Option<(u32, [f32; 3])> {
        let dir = Vec3::from(rayDir).normalize_or_zero();
        if dir.length_squared() < 1e-12 {
            return None;
        }
        let orig = Vec3::from(rayOrigin);
        let dArr = dir.to_array();
        let mut best: Option<(f32, u32)> = None;
        for &fid in allowed {
            let Some(&(bmin, bmax)) = self.faceBboxes.get(&fid) else {
                continue;
            };
            let mut tmin = f32::NEG_INFINITY;
            let mut tmax = f32::INFINITY;
            let mut missed = false;
            for k in 0..3 {
                if dArr[k].abs() < 1e-12 {
                    if rayOrigin[k] < bmin[k] || rayOrigin[k] > bmax[k] {
                        missed = true;
                        break;
                    }
                } else {
                    let inv = 1.0 / dArr[k];
                    let t1 = (bmin[k] - rayOrigin[k]) * inv;
                    let t2 = (bmax[k] - rayOrigin[k]) * inv;
                    tmin = tmin.max(t1.min(t2));
                    tmax = tmax.min(t1.max(t2));
                }
            }
            if missed || tmax < tmin.max(0.0) {
                continue;
            }
            if let Some(tris) = self.faceTris.get(&fid) && !tris.is_empty() {
                for tri in tris {
                    let e1 = tri[1] - tri[0];
                    let e2 = tri[2] - tri[0];
                    let h = dir.cross(e2);
                    let a = e1.dot(h);
                    if a.abs() < 1e-10 {
                        continue;
                    }
                    let f = 1.0 / a;
                    let s = orig - tri[0];
                    let u = f * s.dot(h);
                    if !(0.0..=1.0).contains(&u) {
                        continue;
                    }
                    let q = s.cross(e1);
                    let v = f * dir.dot(q);
                    if v < 0.0 || u + v > 1.0 {
                        continue;
                    }
                    let t = f * e2.dot(q);
                    if t > 1e-6 && best.is_none_or(|(bt, _)| t < bt) {
                        let hp = (orig + dir * t).to_array();
                        if !Self::isPointClipped(hp, sectionPlanes) {
                            best = Some((t, fid));
                        }
                    }
                }
            } else {
                let t = tmin.max(0.0);
                let hp = (orig + dir * t).to_array();
                if !Self::isPointClipped(hp, sectionPlanes) && best.is_none_or(|(bt, _)| t < bt) {
                    best = Some((t, fid));
                }
            }
        }
        best.map(|(t, fid)| (fid, (orig + dir * t).to_array()))
    }

    pub fn pickEdge(
        &self,
        screenPos: [f32; 2],
        viewProj: Mat4,
        vpMin: [f32; 2],
        vpSize: [f32; 2],
        maxPx: f32,
        allowedFaces: &BTreeSet<u32>,
        sectionPlanes: &[[f32; 4]],
        frontHitNdcZ: Option<f32>,
    ) -> Option<usize> {
        let mut best: Option<(f32, usize)> = None;
        let p = glam::Vec2::from(screenPos);
        let zTol = frontHitNdcZ.map(|fz| (fz * 0.04).max(1.5e-3)).unwrap_or(0.0);
        for (idx, seg) in self.edgeSegments.iter().enumerate() {
            if !allowedFaces.is_empty()
                && !allowedFaces.contains(&seg.faceIdA)
                && !allowedFaces.contains(&seg.faceIdB)
            {
                continue;
            }
            if Self::isPointClipped(seg.a, sectionPlanes) && Self::isPointClipped(seg.b, sectionPlanes) {
                continue;
            }
            let (Some(sa), Some(sb)) = (
                OrbitCamera::projectWithViewProj(Vec3::from(seg.a), viewProj, vpMin, vpSize),
                OrbitCamera::projectWithViewProj(Vec3::from(seg.b), viewProj, vpMin, vpSize),
            ) else {
                continue;
            };
            let va = glam::Vec2::from(sa);
            let vb = glam::Vec2::from(sb);
            let ab = vb - va;
            let lenSq = ab.length_squared();
            let t = if lenSq > 1e-6 {
                ((p - va).dot(ab) / lenSq).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let d = (p - (va + ab * t)).length();
            if d > maxPx {
                continue;
            }
            let hitW = Vec3::from(seg.a).lerp(Vec3::from(seg.b), t);
            if Self::isPointClipped(hitW.to_array(), sectionPlanes) {
                continue;
            }
            if let Some(fz) = frontHitNdcZ {
                let clip = viewProj * hitW.extend(1.0);
                if clip.w > 1e-6 {
                    let candZ = clip.z / clip.w;
                    if candZ < fz - zTol {
                        continue;
                    }
                }
            }
            if best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, idx));
            }
        }
        best.map(|(_, idx)| idx)
    }

    pub fn pickVertex(
        &self,
        screenPos: [f32; 2],
        viewProj: Mat4,
        vpMin: [f32; 2],
        vpSize: [f32; 2],
        maxPx: f32,
        allowedFaces: &BTreeSet<u32>,
        sectionPlanes: &[[f32; 4]],
        frontHitNdcZ: Option<f32>,
    ) -> Option<usize> {
        let mut best: Option<(f32, usize)> = None;
        let p = glam::Vec2::from(screenPos);
        let zTol = frontHitNdcZ.map(|fz| (fz * 0.04).max(1.5e-3)).unwrap_or(0.0);
        for (idx, v) in self.cornerVertices.iter().enumerate() {
            if !allowedFaces.is_empty() && v.faceId != 0 && !allowedFaces.contains(&v.faceId) {
                continue;
            }
            if Self::isPointClipped(v.pos, sectionPlanes) {
                continue;
            }
            let Some(sv) = OrbitCamera::projectWithViewProj(Vec3::from(v.pos), viewProj, vpMin, vpSize) else {
                continue;
            };
            let d = (p - glam::Vec2::from(sv)).length();
            if d > maxPx {
                continue;
            }
            if let Some(fz) = frontHitNdcZ {
                let clip = viewProj * Vec3::from(v.pos).extend(1.0);
                if clip.w > 1e-6 {
                    let candZ = clip.z / clip.w;
                    if candZ < fz - zTol {
                        continue;
                    }
                }
            }
            if best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, idx));
            }
        }
        best.map(|(_, idx)| idx)
    }

    pub fn selectCoplanar(
        &self,
        seeds: &BTreeSet<u32>,
        maxAngleDeg: f32,
        planeTol: f32,
        allowed: &BTreeSet<u32>,
    ) -> BTreeSet<u32> {
        let mut out = BTreeSet::new();
        let cosThresh = maxAngleDeg.to_radians().cos();
        for &seed in seeds {
            let (Some(&snRaw), Some(&scRaw)) = (self.faceNormals.get(&seed), self.faceCentroids.get(&seed)) else {
                continue;
            };
            let sn = Vec3::from(snRaw).normalize_or_zero();
            let sc = Vec3::from(scRaw);
            out.insert(seed);
            for &cand in allowed {
                if out.contains(&cand) {
                    continue;
                }
                let (Some(&cnRaw), Some(&ccRaw)) = (self.faceNormals.get(&cand), self.faceCentroids.get(&cand)) else {
                    continue;
                };
                let cn = Vec3::from(cnRaw).normalize_or_zero();
                if sn.dot(cn).abs() >= cosThresh {
                    let dist = (Vec3::from(ccRaw) - sc).dot(sn).abs();
                    if dist <= planeTol {
                        out.insert(cand);
                    }
                }
            }
        }
        out
    }

    pub fn selectEqualArea(
        &self,
        seeds: &BTreeSet<u32>,
        relTol: f64,
        allowed: &BTreeSet<u32>,
    ) -> BTreeSet<u32> {
        let mut out = BTreeSet::new();
        for &seed in seeds {
            let Some(&sa) = self.faceAreas.get(&seed) else {
                continue;
            };
            out.insert(seed);
            let tol = (sa.abs() * relTol).max(1e-9);
            for &cand in allowed {
                if let Some(&ca) = self.faceAreas.get(&cand)
                    && (ca - sa).abs() <= tol
                {
                    out.insert(cand);
                }
            }
        }
        out
    }

    pub fn frustumBoxPick(
        &self,
        boxSel: &BoxSel,
        viewProj: Mat4,
        vpRectMin: [f32; 2],
        vpRectSize: [f32; 2],
        allowed: &BTreeSet<u32>,
        sectionPlanes: &[[f32; 4]],
    ) -> Vec<u32> {
        if vpRectSize[0] <= 0.0 || vpRectSize[1] <= 0.0 {
            return Vec::new();
        }

        let mut out = Vec::new();
        for &fid in allowed {
            let matched = if let Some(tris) = self.faceTris.get(&fid)
                && !tris.is_empty()
            {
                let unclipped = |tri: &[Vec3; 3]| -> bool {
                    sectionPlanes.is_empty()
                        || !tri.iter().all(|v| Self::isPointClipped(v.to_array(), sectionPlanes))
                };
                match boxSel.mode {
                    BoxSelMode::Window => tris.iter().filter(|tri| unclipped(tri)).all(|tri| {
                        tri.iter().all(|&v| {
                            OrbitCamera::projectWithViewProj(v, viewProj, vpRectMin, vpRectSize)
                                .is_some_and(|p| boxSel.containsPoint(p))
                        })
                    }) && tris.iter().any(|tri| unclipped(tri)),
                    BoxSelMode::Crossing => tris.iter().filter(|tri| unclipped(tri)).any(|tri| {
                        let p0 = OrbitCamera::projectWithViewProj(tri[0], viewProj, vpRectMin, vpRectSize);
                        let p1 = OrbitCamera::projectWithViewProj(tri[1], viewProj, vpRectMin, vpRectSize);
                        let p2 = OrbitCamera::projectWithViewProj(tri[2], viewProj, vpRectMin, vpRectSize);
                        match (p0, p1, p2) {
                            (Some(a), Some(b), Some(c)) => {
                                triIntersectsBox2d([a, b, c], boxSel)
                            }
                            _ => {
                                if [p0, p1, p2]
                                    .into_iter()
                                    .flatten()
                                    .any(|p| boxSel.containsPoint(p))
                                {
                                    return true;
                                }
                                for (pa, pb) in [(p0, p1), (p1, p2), (p2, p0)] {
                                    if let (Some(a), Some(b)) = (pa, pb)
                                        && segmentIntersectsBox(a, b, boxSel.min, boxSel.max)
                                    {
                                        return true;
                                    }
                                }
                                false
                            }
                        }
                    }),
                }
            } else {
                let Some(&(bmin, bmax)) = self.faceBboxes.get(&fid) else {
                    continue;
                };
                let corners = [
                    [bmin[0], bmin[1], bmin[2]],
                    [bmax[0], bmin[1], bmin[2]],
                    [bmin[0], bmax[1], bmin[2]],
                    [bmax[0], bmax[1], bmin[2]],
                    [bmin[0], bmin[1], bmax[2]],
                    [bmax[0], bmin[1], bmax[2]],
                    [bmin[0], bmax[1], bmax[2]],
                    [bmax[0], bmax[1], bmax[2]],
                ];

                let mut allValid = true;
                let mut allInside = true;
                let mut pmin = [f32::INFINITY; 2];
                let mut pmax = [f32::NEG_INFINITY; 2];
                let mut anyValid = false;

                for c in corners {
                    let Some([sx, sy]) =
                        OrbitCamera::projectWithViewProj(Vec3::from(c), viewProj, vpRectMin, vpRectSize)
                    else {
                        allValid = false;
                        allInside = false;
                        continue;
                    };
                    anyValid = true;
                    pmin[0] = pmin[0].min(sx);
                    pmin[1] = pmin[1].min(sy);
                    pmax[0] = pmax[0].max(sx);
                    pmax[1] = pmax[1].max(sy);
                    if !boxSel.containsPoint([sx, sy]) {
                        allInside = false;
                    }
                }

                match boxSel.mode {
                    BoxSelMode::Window => allValid && allInside,
                    BoxSelMode::Crossing => anyValid && boxSel.intersectsRect(pmin, pmax),
                }
            };
            if matched {
                out.push(fid);
            }
        }
        out
    }
}

enum FaceIdLookup<'a> {
    PerTri { ids: Option<&'a [u32]>, offset: u32 },
}

impl<'a> FaceIdLookup<'a> {
    fn faceIdForTri(&self, triIdx: usize, _vert0: usize) -> Option<u32> {
        match self {
            Self::PerTri { ids, offset } => {
                let local = ids.and_then(|v| v.get(triIdx).copied()).unwrap_or(1).max(1);
                Some(local.saturating_add(*offset))
            }
        }
    }
}


trait ChunkFaceHelper {
    fn triNumOrChunkFaces(&self, offset: u32) -> FaceIdLookup<'_>;
}

impl ChunkFaceHelper for CadmChunk {
    fn triNumOrChunkFaces(&self, offset: u32) -> FaceIdLookup<'_> {
        FaceIdLookup::PerTri {
            ids: self.triFaceIds.as_deref(),
            offset,
        }
    }
}


pub struct NamedPatchManager;

impl NamedPatchManager {
    pub fn sanitizeOpenfoamName(raw: &str) -> String {
        let trimmed = raw.trim();
        if trimmed.is_empty() || !trimmed.chars().any(|c| c.is_ascii_alphanumeric()) {
            return String::new();
        }
        let mut out: String = trimmed
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        if let Some(first) = out.chars().next()
            && !(first.is_ascii_alphabetic() || first == '_')
        {
            out.insert_str(0, "p_");
        }
        out
    }

    pub fn isValidOpenfoamName(name: &str) -> bool {
        if name.is_empty() || !name.is_ascii() || name.chars().any(|c| c.is_ascii_whitespace()) {
            return false;
        }
        let mut chars = name.chars();
        let Some(first) = chars.next() else {
            return false;
        };
        if !(first.is_ascii_alphabetic() || first == '_') {
            return false;
        }
        chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.')
    }

    pub fn groupForFace(groups: &[NamedPatchGroup], faceId: u32) -> Option<u32> {
        groups
            .iter()
            .find(|g| g.faceIds.contains(&faceId))
            .map(|g| g.id)
    }

    pub fn unassignedFaces(
        patches: &[PatchInfo],
        groups: &[NamedPatchGroup],
    ) -> BTreeSet<u32> {
        let assigned: HashSet<u32> = groups
            .iter()
            .flat_map(|g| g.faceIds.iter().copied())
            .collect();
        patches
            .iter()
            .filter(|p| p.visible && !p.suppressed && !assigned.contains(&p.faceId))
            .map(|p| p.faceId)
            .collect()
    }

    pub fn createOrAppendGroup(
        groups: &mut Vec<NamedPatchGroup>,
        rawName: &str,
        roleId: &str,
        faceIds: &BTreeSet<u32>,
        topo: &SceneTopologyCache,
        schema: &PhysicsSchemaRegistry,
    ) -> Result<(u32, bool), String> {
        let name = Self::sanitizeOpenfoamName(rawName);
        if name.is_empty() || !Self::isValidOpenfoamName(&name) {
            return Err("Invalid OpenFOAM patch name".to_string());
        }
        if faceIds.is_empty() {
            return Err("Cannot create patch group with zero faces".to_string());
        }

        let targetExistingId = groups.iter().find(|g| g.name == name).map(|g| g.id);
        let mut emptiedGroupIds: HashSet<u32> = HashSet::new();

        for g in groups.iter_mut() {
            if Some(g.id) == targetExistingId {
                continue;
            }
            let before = g.faceIds.len();
            if before == 0 {
                continue;
            }
            let hasAlignedSigs = g.faceSignatures.len() == before;
            let mut keptIds = Vec::with_capacity(before);
            let mut keptSigs = Vec::new();
            let mut changed = false;

            for (idx, &fid) in g.faceIds.iter().enumerate() {
                if faceIds.contains(&fid) {
                    changed = true;
                } else {
                    keptIds.push(fid);
                    if let Some(sig) = topo.signatureForFace(fid) {
                        keptSigs.push(sig);
                    } else if hasAlignedSigs {
                        keptSigs.push(g.faceSignatures[idx]);
                    }
                }
            }

            if changed {
                g.faceIds = keptIds;
                if g.faceIds.is_empty() {
                    g.faceSignatures.clear();
                    emptiedGroupIds.insert(g.id);
                } else if keptSigs.len() == g.faceIds.len() {
                    g.faceSignatures = keptSigs;
                } else {
                    g.faceSignatures = g
                        .faceIds
                        .iter()
                        .filter_map(|fid| topo.signatureForFace(*fid))
                        .collect();
                }
            }
        }

        if !emptiedGroupIds.is_empty() {
            groups.retain(|g| !emptiedGroupIds.contains(&g.id));
        }

        if let Some(existingId) = targetExistingId
            && let Some(group) = groups.iter_mut().find(|g| g.id == existingId)
        {
            let mut merged: BTreeSet<u32> = group.faceIds.iter().copied().collect();
            merged.extend(faceIds.iter().copied());
            group.faceIds = merged.into_iter().collect();
            let sigs: Vec<FaceSignature> = group
                .faceIds
                .iter()
                .filter_map(|fid| topo.signatureForFace(*fid))
                .collect();
            if sigs.len() == group.faceIds.len() {
                group.faceSignatures = sigs;
            }
            return Ok((existingId, true));
        }

        let newId = groups
            .iter()
            .map(|g| g.id)
            .max()
            .unwrap_or(0)
            .saturating_add(1);
        let _ = schema;
        let usedColors: Vec<[u8; 4]> = groups.iter().map(|g| g.color).collect();
        let color = freeFOAMProtocol::allocateUniquePatchColor(&usedColors, false);
        let newFaceIds: Vec<u32> = faceIds.iter().copied().collect();
        let faceSignatures: Vec<FaceSignature> = newFaceIds
            .iter()
            .filter_map(|fid| topo.signatureForFace(*fid))
            .collect();

        groups.push(NamedPatchGroup {
            id: newId,
            name,
            roleId: roleId.to_string(),
            faceIds: newFaceIds,
            faceSignatures,
            color,
            visible: true,
            suppressed: false,
            fieldBcs: BTreeMap::new(),
        });

        Ok((newId, false))
    }

    pub fn removeFacesFromGroup(
        groups: &mut Vec<NamedPatchGroup>,
        groupId: u32,
        faceIds: &BTreeSet<u32>,
    ) {
        if faceIds.is_empty() {
            return;
        }
        let mut shouldPrune = false;
        if let Some(g) = groups.iter_mut().find(|g| g.id == groupId) {
            let before = g.faceIds.len();
            let hasAlignedSigs = g.faceSignatures.len() == before;
            let mut keptIds = Vec::with_capacity(before);
            let mut keptSigs = Vec::new();
            let mut changed = false;

            for (idx, &fid) in g.faceIds.iter().enumerate() {
                if faceIds.contains(&fid) {
                    changed = true;
                } else {
                    keptIds.push(fid);
                    if hasAlignedSigs {
                        keptSigs.push(g.faceSignatures[idx]);
                    }
                }
            }

            if changed {
                g.faceIds = keptIds;
                if hasAlignedSigs {
                    g.faceSignatures = keptSigs;
                }
                if g.faceIds.is_empty() {
                    shouldPrune = true;
                }
            }
        }
        if shouldPrune {
            groups.retain(|g| g.id != groupId);
        }
    }

    pub fn mergeGroups(
        groups: &mut Vec<NamedPatchGroup>,
        targetId: u32,
        sourceIds: &[u32],
        topo: &SceneTopologyCache,
    ) {
        if !groups.iter().any(|g| g.id == targetId) {
            return;
        }
        let sourceSet: HashSet<u32> = sourceIds
            .iter()
            .copied()
            .filter(|&id| id != targetId)
            .collect();
        if sourceSet.is_empty() {
            return;
        }

        let mut extraFaces: Vec<u32> = Vec::new();
        for g in groups.iter() {
            if sourceSet.contains(&g.id) {
                extraFaces.extend(g.faceIds.iter().copied());
            }
        }
        groups.retain(|g| !sourceSet.contains(&g.id));

        if let Some(target) = groups.iter_mut().find(|g| g.id == targetId) {
            let mut merged: BTreeSet<u32> = target.faceIds.iter().copied().collect();
            merged.extend(extraFaces);
            target.faceIds = merged.into_iter().collect();
            let sigs: Vec<FaceSignature> = target
                .faceIds
                .iter()
                .filter_map(|fid| topo.signatureForFace(*fid))
                .collect();
            if sigs.len() == target.faceIds.len() {
                target.faceSignatures = sigs;
            } else {
                target.faceSignatures.clear();
            }
        }
    }

    pub fn deleteGroup(groups: &mut Vec<NamedPatchGroup>, groupId: u32) {
        groups.retain(|g| g.id != groupId);
    }

    pub fn rematchAfterReload(
        groups: &mut [NamedPatchGroup],
        topo: &SceneTopologyCache,
    ) {
        if topo.faceCentroids.is_empty() {
            return;
        }
        let mut tagToFaces: HashMap<u64, Vec<u32>> = HashMap::new();
        let mut prefixToFaces: HashMap<u64, Vec<u32>> = HashMap::new();
        for (&fid, &tag) in &topo.faceTags {
            if tag != 0 {
                tagToFaces.entry(tag).or_default().push(fid);
                let prefix = tag >> 12;
                if prefix != 0 {
                    prefixToFaces.entry(prefix).or_default().push(fid);
                }
            }
        }
        let mut usedFaces: HashSet<u32> = HashSet::new();

        for g in groups.iter_mut() {
            if g.faceSignatures.is_empty() {
                continue;
            }
            let mut matchedIds = BTreeSet::new();
            for sig in &g.faceSignatures {
                if sig.persistentTag != 0 {
                    if let Some(cands) = tagToFaces.get(&sig.persistentTag)
                        && let Some(&fid) = cands.iter().find(|f| !usedFaces.contains(f))
                    {
                        usedFaces.insert(fid);
                        matchedIds.insert(fid);
                        continue;
                    }
                    let sigPrefix = sig.persistentTag >> 12;
                    if sigPrefix != 0 && let Some(splitCands) = prefixToFaces.get(&sigPrefix) {
                        let mut claimedAny = false;
                        for &fid in splitCands {
                            if !usedFaces.contains(&fid) {
                                usedFaces.insert(fid);
                                matchedIds.insert(fid);
                                claimedAny = true;
                            }
                        }
                        if claimedAny {
                            continue;
                        }
                    }
                }

                let areaTol = (sig.areaM2.abs() * 0.05).max(1e-7);
                let charLen = sig.areaM2.abs().sqrt().max(1e-3) as f32;
                let distTol = (charLen * 0.1).max(1e-3);
                let sigC = Vec3::from(sig.centroid);
                let sigN = Vec3::from(sig.normal).normalize_or_zero();

                let mut best: Option<(f64, u32)> = None;
                for (&fid, &area) in &topo.faceAreas {
                    if usedFaces.contains(&fid) {
                        continue;
                    }
                    let areaDiff = (area - sig.areaM2).abs();
                    if areaDiff > areaTol {
                        continue;
                    }
                    let (Some(&cRaw), Some(&nRaw)) =
                        (topo.faceCentroids.get(&fid), topo.faceNormals.get(&fid))
                    else {
                        continue;
                    };
                    let dist = (Vec3::from(cRaw) - sigC).length();
                    if dist > distTol {
                        continue;
                    }
                    let nDot = Vec3::from(nRaw).normalize_or_zero().dot(sigN);
                    if nDot < 0.90 {
                        continue;
                    }
                    let score = (dist / distTol) as f64
                        + (areaDiff / areaTol)
                        + (1.0 - nDot as f64);
                    if best.is_none_or(|(bScore, _)| score < bScore) {
                        best = Some((score, fid));
                    }
                }

                if let Some((_, fid)) = best {
                    usedFaces.insert(fid);
                    matchedIds.insert(fid);
                }
            }
            g.faceIds = matchedIds.into_iter().collect();
            g.faceSignatures = g
                .faceIds
                .iter()
                .filter_map(|fid| topo.signatureForFace(*fid))
                .collect();
        }
    }
}

pub fn rayIntersectCompassPlane(
    rayOrigin: [f64; 3],
    rayDir: [f64; 3],
    ucs: &CompassUcs,
) -> Option<[f64; 2]> {
    let ro = DVec3::from_array(rayOrigin);
    let rd = DVec3::from_array(rayDir);
    let orig = DVec3::from_array(ucs.origin);
    let xAxis = DVec3::from_array(ucs.xAxis);
    let yAxis = DVec3::from_array(ucs.yAxis);
    let zAxis = DVec3::from_array(ucs.zAxis);
    let denom = rd.dot(zAxis);
    if denom.abs() < 1e-10 {
        return None;
    }
    let t = (orig - ro).dot(zAxis) / denom;
    if !t.is_finite() || t <= 0.0 {
        return None;
    }
    let hit = ro + rd * t;
    let rel = hit - orig;
    Some([rel.dot(xAxis), rel.dot(yAxis)])
}

pub fn viewportRay64(
    cam: &OrbitCamera,
    vpRect: egui::Rect,
    screenPos: [f32; 2],
) -> Option<([f64; 3], [f64; 3])> {
    if vpRect.width() < 2.0 || vpRect.height() < 2.0 {
        return None;
    }
    let aspect = (vpRect.width() / vpRect.height()).max(0.01);
    let invVp = cam.viewProjReversedZ(aspect).inverse();
    let nx = ((screenPos[0] - vpRect.left()) / vpRect.width()) * 2.0 - 1.0;
    let ny = 1.0 - ((screenPos[1] - vpRect.top()) / vpRect.height()) * 2.0;
    let pNear = invVp * glam::Vec4::new(nx, ny, 1.0, 1.0);
    let pFar = invVp * glam::Vec4::new(nx, ny, 0.0002, 1.0);
    if pNear.w.abs() < 1e-9 || pFar.w.abs() < 1e-9 {
        return None;
    }
    let o = DVec3::new(
        (pNear.x / pNear.w) as f64,
        (pNear.y / pNear.w) as f64,
        (pNear.z / pNear.w) as f64,
    );
    let f = DVec3::new(
        (pFar.x / pFar.w) as f64,
        (pFar.y / pFar.w) as f64,
        (pFar.z / pFar.w) as f64,
    );
    let d = (f - o).normalize_or_zero();
    if d.length_squared() < 0.5 {
        return None;
    }
    Some((o.to_array(), d.to_array()))
}

pub fn adaptiveGridStepM(camDist: f64) -> f64 {
    let logD = (camDist.max(0.05) * 0.12).log10();
    let baseExp = logD.floor();
    let frac = logD - baseExp;
    let s0 = 10.0_f64.powf(baseExp);
    if frac < 0.72 { s0 } else { s0 * 10.0 }
}

fn intersectLineLine(
    a0: [f64; 2],
    a1: [f64; 2],
    b0: [f64; 2],
    b1: [f64; 2],
) -> Option<[f64; 2]> {
    let dax = a1[0] - a0[0];
    let day = a1[1] - a0[1];
    let dbx = b1[0] - b0[0];
    let dby = b1[1] - b0[1];
    let denom = dax * dby - day * dbx;
    if denom.abs() < 1e-11 {
        return None;
    }
    let rx = b0[0] - a0[0];
    let ry = b0[1] - a0[1];
    let t = (rx * dby - ry * dbx) / denom;
    let u = (rx * day - ry * dax) / denom;
    if (-1e-4..=1.0 + 1e-4).contains(&t) && (-1e-4..=1.0 + 1e-4).contains(&u) {
        Some([a0[0] + t * dax, a0[1] + t * day])
    } else {
        None
    }
}

fn intersectLineCircle(
    a0: [f64; 2],
    a1: [f64; 2],
    c: [f64; 2],
    r: f64,
) -> Vec<[f64; 2]> {
    let mut out = Vec::new();
    let dx = a1[0] - a0[0];
    let dy = a1[1] - a0[1];
    let fx = a0[0] - c[0];
    let fy = a0[1] - c[1];
    let aa = dx * dx + dy * dy;
    if aa < 1e-14 {
        return out;
    }
    let bb = 2.0 * (fx * dx + fy * dy);
    let cc = fx * fx + fy * fy - r * r;
    let disc = bb * bb - 4.0 * aa * cc;
    if disc < -1e-12 {
        return out;
    }
    let sd = disc.max(0.0).sqrt();
    for t in [(-bb - sd) / (2.0 * aa), (-bb + sd) / (2.0 * aa)] {
        if (-1e-4..=1.0 + 1e-4).contains(&t) {
            out.push([a0[0] + t * dx, a0[1] + t * dy]);
        }
    }
    out
}

fn intersectCircleCircle(
    c0: [f64; 2],
    r0: f64,
    c1: [f64; 2],
    r1: f64,
) -> Vec<[f64; 2]> {
    let mut out = Vec::new();
    let dx = c1[0] - c0[0];
    let dy = c1[1] - c0[1];
    let d = dx.hypot(dy);
    if d < 1e-9 || d > r0 + r1 + 1e-7 || d < (r0 - r1).abs() - 1e-7 {
        return out;
    }
    let a = (r0 * r0 - r1 * r1 + d * d) / (2.0 * d);
    let h2 = (r0 * r0 - a * a).max(0.0);
    let h = h2.sqrt();
    let xm = c0[0] + a * dx / d;
    let ym = c0[1] + a * dy / d;
    let rx = -dy * h / d;
    let ry = dx * h / d;
    out.push([xm + rx, ym + ry]);
    if h > 1e-8 {
        out.push([xm - rx, ym - ry]);
    }
    out
}

fn circleTangentsFromPoint(p: [f64; 2], c: [f64; 2], r: f64) -> Vec<[f64; 2]> {
    let dx = p[0] - c[0];
    let dy = p[1] - c[1];
    let d = dx.hypot(dy);
    if d <= r + 1e-7 || r < 1e-7 {
        return Vec::new();
    }
    let base = dy.atan2(dx);
    let off = (r / d).clamp(-1.0, 1.0).acos();
    vec![
        [c[0] + r * (base + off).cos(), c[1] + r * (base + off).sin()],
        [c[0] + r * (base - off).cos(), c[1] + r * (base - off).sin()],
    ]
}

fn perpFootOnSegment(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> Option<[f64; 2]> {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let len2 = dx * dx + dy * dy;
    if len2 < 1e-12 {
        return None;
    }
    let t = ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2;
    if (0.0..=1.0).contains(&t) {
        Some([a[0] + t * dx, a[1] + t * dy])
    } else {
        None
    }
}

fn perpFootOnCircle(p: [f64; 2], c: [f64; 2], r: f64) -> Vec<[f64; 2]> {
    let dx = p[0] - c[0];
    let dy = p[1] - c[1];
    let d = dx.hypot(dy);
    if d < 1e-7 || r < 1e-7 {
        return Vec::new();
    }
    let ux = dx / d;
    let uy = dy / d;
    vec![
        [c[0] + ux * r, c[1] + uy * r],
        [c[0] - ux * r, c[1] - uy * r],
    ]
}

fn isAngleInArcSpan(pt: [f64; 2], cx: f64, cy: f64, a0Deg: f64, a1Deg: f64) -> bool {
    let span = a1Deg - a0Deg;
    let ang = (pt[1] - cy).atan2(pt[0] - cx).to_degrees();
    let eps = 1e-3;
    if span >= 0.0 {
        let d = (ang - a0Deg).rem_euclid(360.0);
        d <= span + eps || d >= 360.0 - eps
    } else {
        let d = (a0Deg - ang).rem_euclid(360.0);
        d <= (-span) + eps || d >= 360.0 - eps
    }
}

fn isSliceClipped(pt: [f64; 3], slicePlane: Option<([f64; 3], [f64; 3])>) -> bool {
    slicePlane.is_some_and(|(o, n)| {
        (pt[0] - o[0]) * n[0] + (pt[1] - o[1]) * n[1] + (pt[2] - o[2]) * n[2] > 1e-4
    })
}

pub struct SnapResult {
    pub hit: Option<SnapHit>,
    pub alignGuideU: Option<f64>,
    pub alignGuideV: Option<f64>,
}

pub struct OsnapEngine;

impl OsnapEngine {
    #[allow(clippy::too_many_arguments)]
    pub fn resolvePickOrigin3D(
        cam: &OrbitCamera,
        vpRect: egui::Rect,
        pointerPx: [f32; 2],
        ucs: &CompassUcs,
        topo: &SceneTopologyCache,
        allowedFaces: &BTreeSet<u32>,
        slicePlane: Option<([f64; 3], [f64; 3])>,
        snapRadiusPx: f32,
    ) -> Option<SnapHit> {
        let aspect = (vpRect.width() / vpRect.height()).max(0.01);
        let vpMat = cam.viewProjReversedZ(aspect);
        let proj3d = |w: [f64; 3]| -> Option<[f32; 2]> {
            let clip = vpMat * glam::Vec4::new(w[0] as f32, w[1] as f32, w[2] as f32, 1.0);
            if clip.w <= 1e-6 {
                return None;
            }
            let ndc = clip / clip.w;
            Some([
                vpRect.left() + (ndc.x * 0.5 + 0.5) * vpRect.width(),
                vpRect.top() + (0.5 - ndc.y * 0.5) * vpRect.height(),
            ])
        };

        let mut best: Option<(f32, [f64; 3], [f32; 2], SnapKind)> = None;
        for v in &topo.cornerVertices {
            if !allowedFaces.contains(&v.faceId) {
                continue;
            }
            let w = [v.pos[0] as f64, v.pos[1] as f64, v.pos[2] as f64];
            if isSliceClipped(w, slicePlane) {
                continue;
            }
            if let Some(sp) = proj3d(w) {
                let d = (sp[0] - pointerPx[0]).hypot(sp[1] - pointerPx[1]);
                if d <= snapRadiusPx && best.is_none_or(|(bd, _, _, _)| d < bd) {
                    best = Some((d, w, sp, SnapKind::Endpoint));
                }
            }
        }
        if best.is_none() {
            for seg in &topo.edgeSegments {
                if !allowedFaces.contains(&seg.faceIdA) && !allowedFaces.contains(&seg.faceIdB) {
                    continue;
                }
                let w = [
                    0.5 * (seg.a[0] as f64 + seg.b[0] as f64),
                    0.5 * (seg.a[1] as f64 + seg.b[1] as f64),
                    0.5 * (seg.a[2] as f64 + seg.b[2] as f64),
                ];
                if isSliceClipped(w, slicePlane) {
                    continue;
                }
                if let Some(sp) = proj3d(w) {
                    let d = (sp[0] - pointerPx[0]).hypot(sp[1] - pointerPx[1]);
                    if d <= snapRadiusPx && best.is_none_or(|(bd, _, _, _)| d < bd) {
                        best = Some((d, w, sp, SnapKind::Midpoint));
                    }
                }
            }
        }
        if let Some((_, world, screenPos, kind)) = best {
            let loc = ucs.worldToLocal(world);
            return Some(SnapHit {
                uv: [loc[0], loc[1]],
                world,
                screenPos,
                kind,
            });
        }
        let (rayO, rayD) = viewportRay64(cam, vpRect, pointerPx)?;
        let uv = rayIntersectCompassPlane(rayO, rayD, ucs)?;
        let world = ucs.localToWorld(uv[0], uv[1]);
        let screenPos = proj3d(world).unwrap_or(pointerPx);
        Some(SnapHit {
            uv,
            world,
            screenPos,
            kind: SnapKind::Grid,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn resolveSnap(
        cam: &OrbitCamera,
        vpRect: egui::Rect,
        pointerPx: [f32; 2],
        ucs: &CompassUcs,
        cfg: &OsnapConfig,
        entities: &[SketchEntity2D],
        draftPts: &[[f64; 2]],
        topo: &SceneTopologyCache,
        allowedFaces: &BTreeSet<u32>,
        slicePlane: Option<([f64; 3], [f64; 3])>,
        snapRadiusPx: f32,
        disableSnapAlt: bool,
        orthoShift: bool,
    ) -> SnapResult {
        let Some((rayO, rayD)) = viewportRay64(cam, vpRect, pointerPx) else {
            return SnapResult {
                hit: None,
                alignGuideU: None,
                alignGuideV: None,
            };
        };
        let Some(rawUv) = rayIntersectCompassPlane(rayO, rayD, ucs) else {
            return SnapResult {
                hit: None,
                alignGuideU: None,
                alignGuideV: None,
            };
        };
        let aspect = (vpRect.width() / vpRect.height()).max(0.01);
        let vpMat = cam.viewProjReversedZ(aspect);

        let projectUv = |uv: [f64; 2]| -> Option<[f32; 2]> {
            let w = ucs.localToWorld(uv[0], uv[1]);
            let clip = vpMat * glam::Vec4::new(w[0] as f32, w[1] as f32, w[2] as f32, 1.0);
            if clip.w <= 1e-6 {
                return None;
            }
            let ndc = clip / clip.w;
            Some([
                vpRect.left() + (ndc.x * 0.5 + 0.5) * vpRect.width(),
                vpRect.top() + (0.5 - ndc.y * 0.5) * vpRect.height(),
            ])
        };

        let onCircleOrArc = |pt: [f64; 2], c: [f64; 2], span: Option<(f64, f64)>| -> bool {
            span.is_none_or(|(a0, a1)| isAngleInArcSpan(pt, c[0], c[1], a0, a1))
        };

        let mut uv = rawUv;
        let mut kind = SnapKind::None;
        let mut alignGuideU: Option<f64> = None;
        let mut alignGuideV: Option<f64> = None;

        let anyOsnapOn = cfg.grid
            || cfg.endpoint
            || cfg.midpoint
            || cfg.center
            || cfg.intersection
            || cfg.tangent
            || cfg.perpendicular;
        if !disableSnapAlt {
            let tryBest = |candidates: &[[f64; 2]]| -> Option<([f64; 2], [f32; 2])> {
                let mut best: Option<(f32, [f64; 2], [f32; 2])> = None;
                for &c in candidates {
                    if let Some(sp) = projectUv(c) {
                        let dist = (sp[0] - pointerPx[0]).hypot(sp[1] - pointerPx[1]);
                        if dist <= snapRadiusPx && best.is_none_or(|(bd, _, _)| dist < bd) {
                            best = Some((dist, c, sp));
                        }
                    }
                }
                best.map(|(_, c, sp)| (c, sp))
            };

            let mut found = false;
            if cfg.endpoint {
                let mut pts: Vec<[f64; 2]> = Vec::new();
                for e in entities {
                    pts.extend(e.endpoints2d());
                }
                pts.extend(draftPts.iter().copied());
                for v in &topo.cornerVertices {
                    if !allowedFaces.contains(&v.faceId) {
                        continue;
                    }
                    let w = [v.pos[0] as f64, v.pos[1] as f64, v.pos[2] as f64];
                    if isSliceClipped(w, slicePlane) {
                        continue;
                    }
                    let loc = ucs.worldToLocal(w);
                    pts.push([loc[0], loc[1]]);
                }
                if let Some((c, _)) = tryBest(&pts) {
                    uv = c;
                    kind = SnapKind::Endpoint;
                    found = true;
                }
            }

            let mut segs: Vec<([f64; 2], [f64; 2])> = Vec::new();
            let mut circles: Vec<([f64; 2], f64, Option<(f64, f64)>)> = Vec::new();
            if cfg.intersection || cfg.tangent || cfg.perpendicular {
                for e in entities {
                    segs.extend(e.segments2d());
                    match e {
                        SketchEntity2D::Circle { center, radius } => {
                            circles.push((*center, *radius, None));
                        }
                        SketchEntity2D::Arc3Pt { start, mid, end } => {
                            let (cx, cy, r, a0, a1) = arc3PtParams(*start, *mid, *end);
                            if cx.is_finite() && cy.is_finite() && r.is_finite() && r < 1e5 {
                                circles.push(([cx, cy], r, Some((a0, a1))));
                            }
                        }
                        _ => {}
                    }
                }
            }

            if !found && cfg.intersection {
                let mut ixPts: Vec<[f64; 2]> = Vec::new();
                for i in 0..segs.len() {
                    for j in (i + 1)..segs.len() {
                        if let Some(p) = intersectLineLine(segs[i].0, segs[i].1, segs[j].0, segs[j].1) {
                            ixPts.push(p);
                        }
                    }
                    for &(cc, rr, sp) in &circles {
                        for p in intersectLineCircle(segs[i].0, segs[i].1, cc, rr) {
                            if onCircleOrArc(p, cc, sp) {
                                ixPts.push(p);
                            }
                        }
                    }
                }
                for i in 0..circles.len() {
                    for j in (i + 1)..circles.len() {
                        for p in intersectCircleCircle(
                            circles[i].0,
                            circles[i].1,
                            circles[j].0,
                            circles[j].1,
                        ) {
                            if onCircleOrArc(p, circles[i].0, circles[i].2)
                                && onCircleOrArc(p, circles[j].0, circles[j].2)
                            {
                                ixPts.push(p);
                            }
                        }
                    }
                }
                if let Some((c, _)) = tryBest(&ixPts) {
                    uv = c;
                    kind = SnapKind::Intersection;
                    found = true;
                }
            }

            if !found && cfg.midpoint {
                let mut pts: Vec<[f64; 2]> = Vec::new();
                for e in entities {
                    pts.extend(e.midpoints2d());
                }
                for seg in &topo.edgeSegments {
                    if !allowedFaces.contains(&seg.faceIdA) && !allowedFaces.contains(&seg.faceIdB) {
                        continue;
                    }
                    let mw = [
                        0.5 * (seg.a[0] as f64 + seg.b[0] as f64),
                        0.5 * (seg.a[1] as f64 + seg.b[1] as f64),
                        0.5 * (seg.a[2] as f64 + seg.b[2] as f64),
                    ];
                    if isSliceClipped(mw, slicePlane) {
                        continue;
                    }
                    let loc = ucs.worldToLocal(mw);
                    pts.push([loc[0], loc[1]]);
                }
                if let Some((c, _)) = tryBest(&pts) {
                    uv = c;
                    kind = SnapKind::Midpoint;
                    found = true;
                }
            }

            if !found && cfg.center {
                let mut pts: Vec<[f64; 2]> = Vec::new();
                for e in entities {
                    pts.extend(e.centers2d());
                }
                if let Some((c, _)) = tryBest(&pts) {
                    uv = c;
                    kind = SnapKind::Center;
                    found = true;
                }
            }

            if !found && anyOsnapOn {
                if let Some((c, _)) = tryBest(&[[0.0, 0.0]]) {
                    uv = c;
                    kind = SnapKind::Origin;
                    found = true;
                }
            }

            if !found && cfg.perpendicular && let Some(&anchor) = draftPts.last() {
                let mut pPts: Vec<[f64; 2]> = Vec::new();
                for &(a, b) in &segs {
                    if let Some(foot) = perpFootOnSegment(anchor, a, b) {
                        pPts.push(foot);
                    }
                }
                for &(cc, rr, sp) in &circles {
                    for p in perpFootOnCircle(anchor, cc, rr) {
                        if onCircleOrArc(p, cc, sp) {
                            pPts.push(p);
                        }
                    }
                }
                if let Some((c, _)) = tryBest(&pPts) {
                    uv = c;
                    kind = SnapKind::Perpendicular;
                    found = true;
                }
            }

            if !found && cfg.tangent && let Some(&anchor) = draftPts.last() {
                let mut tPts: Vec<[f64; 2]> = Vec::new();
                for &(cc, rr, sp) in &circles {
                    for p in circleTangentsFromPoint(anchor, cc, rr) {
                        if onCircleOrArc(p, cc, sp) {
                            tPts.push(p);
                        }
                    }
                }
                if let Some((c, _)) = tryBest(&tPts) {
                    uv = c;
                    kind = SnapKind::Tangent;
                    found = true;
                }
            }

            if !found && cfg.grid {
                let step = adaptiveGridStepM(cam.distance as f64);
                uv = [
                    (rawUv[0] / step).round() * step,
                    (rawUv[1] / step).round() * step,
                ];
                kind = SnapKind::Grid;
            }
        }

        if orthoShift && let Some(&anchor) = draftPts.last() {
            let prevUv = uv;
            let du = uv[0] - anchor[0];
            let dv = uv[1] - anchor[1];
            if du.abs() >= dv.abs() {
                uv[1] = anchor[1];
                alignGuideV = Some(anchor[1]);
            } else {
                uv[0] = anchor[0];
                alignGuideU = Some(anchor[0]);
            }
            if (uv[0] - prevUv[0]).hypot(uv[1] - prevUv[1]) > 1e-9 {
                kind = SnapKind::None;
            }
        } else if !disableSnapAlt && anyOsnapOn {
            let mut refPts: Vec<[f64; 2]> = vec![[0.0, 0.0]];
            refPts.extend(draftPts.iter().copied());
            for e in entities {
                refPts.extend(e.endpoints2d());
                refPts.extend(e.centers2d());
            }
            let alignPxTol = (snapRadiusPx * 0.55).clamp(5.0, 9.0);
            let mut bestU: Option<(f32, f64)> = None;
            let mut bestV: Option<(f32, f64)> = None;
            for rp in refPts {
                if (rp[0] - uv[0]).hypot(rp[1] - uv[1]) < 1e-5 {
                    continue;
                }
                if let Some(spU) = projectUv([rp[0], uv[1]]) {
                    let duPx = (spU[0] - pointerPx[0]).hypot(spU[1] - pointerPx[1]);
                    if duPx <= alignPxTol && bestU.is_none_or(|(bd, _)| duPx < bd) {
                        bestU = Some((duPx, rp[0]));
                    }
                }
                if let Some(spV) = projectUv([uv[0], rp[1]]) {
                    let dvPx = (spV[0] - pointerPx[0]).hypot(spV[1] - pointerPx[1]);
                    if dvPx <= alignPxTol && bestV.is_none_or(|(bd, _)| dvPx < bd) {
                        bestV = Some((dvPx, rp[1]));
                    }
                }
            }
            if let Some((_, gu)) = bestU {
                if matches!(kind, SnapKind::Grid | SnapKind::None) {
                    uv[0] = gu;
                }
                alignGuideU = Some(gu);
            }
            if let Some((_, gv)) = bestV {
                if matches!(kind, SnapKind::Grid | SnapKind::None) {
                    uv[1] = gv;
                }
                alignGuideV = Some(gv);
            }
        }

        let world = ucs.localToWorld(uv[0], uv[1]);
        let screenPos = projectUv(uv).unwrap_or(pointerPx);
        SnapResult {
            hit: Some(SnapHit {
                uv,
                world,
                screenPos,
                kind,
            }),
            alignGuideU,
            alignGuideV,
        }
    }
}
