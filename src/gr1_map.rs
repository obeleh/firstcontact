//! Binary parser for Ghost Recon 1 (`BeginMapv4.0`) `.map` files and XML
//! companion `.env` / `.mis` files (Issue #56).
//!
//! Layout follows the Red Storm Entertainment `BeginMapv4.0` section-framed
//! binary format (`SectionSize` counts bytes immediately following each
//! section header). Coordinates in GR1 are Z-up `(x, y, z)` in metres and are
//! converted to First Contact's Y-up `(x, z, -y)` space.

use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Gr1Material {
    pub name: String,
    pub diffuse_rgb: [f32; 3],
}

#[derive(Debug, Clone)]
pub struct Gr1Texture {
    pub filename: String,
}

#[derive(Debug, Clone)]
pub struct Gr1Slab {
    pub min: [f32; 3],
    pub max: [f32; 3],
    pub material_index: Option<usize>,
    pub texture_index: Option<usize>,
    pub is_floor: bool,
}

#[derive(Debug, Clone)]
pub struct Gr1Submesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub detail_uvs: Option<Vec<[f32; 2]>>,
    pub indices: Vec<[u32; 3]>,
    pub material_index: Option<usize>,
    pub texture_index: Option<usize>,
    pub detail_texture_index: Option<usize>,
}

#[derive(Debug, Clone)]
pub struct Gr1Geometry {
    pub name: String,
    pub kind_mn: u32,
    pub min: [f32; 3],
    pub max: [f32; 3],
    pub primary_material: Option<usize>,
    pub primary_texture: Option<usize>,
    pub slabs: Vec<Gr1Slab>,
    pub submeshes: Vec<Gr1Submesh>,
}

#[derive(Debug, Clone)]
pub struct Gr1Map {
    pub signature: String,
    pub materials: Vec<Gr1Material>,
    pub textures: Vec<Gr1Texture>,
    pub geometries: Vec<Gr1Geometry>,
}

#[derive(Debug, Clone, Default)]
pub struct Gr1Env {
    pub map_file: Option<String>,
    pub skybox_file: Option<String>,
    pub command_map_bitmap: Option<String>,
    pub fog_near: Option<f32>,
    pub fog_far: Option<f32>,
    pub fog_color: Option<u32>,
}

#[derive(Debug, Clone)]
pub struct Gr1Zone {
    pub name: String,
    /// Centre `(x, y, z)` in GR1 Z-up metres.
    pub center: [f32; 3],
    pub yaw_rad: f32,
}

struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    fn remaining(&self) -> usize {
        self.buf.len().saturating_sub(self.pos)
    }

    fn read_bytes(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self
            .pos
            .checked_add(n)
            .ok_or_else(|| "integer overflow reading GR1 map".to_owned())?;
        if end > self.buf.len() {
            return Err(format!(
                "unexpected EOF at offset {} (needed {n} bytes, {} remaining)",
                self.pos,
                self.remaining()
            ));
        }
        let slice = &self.buf[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn read_u8(&mut self) -> Result<u8, String> {
        Ok(self.read_bytes(1)?[0])
    }

    fn read_u32(&mut self) -> Result<u32, String> {
        let b = self.read_bytes(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn read_f32(&mut self) -> Result<f32, String> {
        let b = self.read_bytes(4)?;
        Ok(f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn read_string(&mut self) -> Result<String, String> {
        let len = self.read_u32()? as usize;
        if len > 4096 {
            return Err(format!(
                "implausible GR1 string length {len} at offset {}",
                self.pos
            ));
        }
        let raw = self.read_bytes(len)?;
        let trimmed = raw.split(|&b| b == 0).next().unwrap_or(raw);
        Ok(String::from_utf8_lossy(trimmed).into_owned())
    }

    /// Parse a standard RSE section header: `(sec_size, mn, version_str, version, name)`.
    /// Returns `(section_body_end, mn, name)`.
    fn read_section_header(&mut self) -> Result<(usize, u32, String), String> {
        let sec_size = self.read_u32()? as usize;
        let mn = self.read_u32()?;
        let _ver_str = self.read_string()?;
        let _ver = self.read_u32()?;
        let name = self.read_string()?;
        let end = self
            .pos
            .checked_add(sec_size)
            .ok_or_else(|| "GR1 section size overflow".to_owned())?;
        if end > self.buf.len() {
            return Err(format!(
                "GR1 section '{name}' extends past EOF (end {end} > {})",
                self.buf.len()
            ));
        }
        Ok((end, mn, name))
    }
}

pub fn parse_gr1_map(bytes: &[u8]) -> Result<Gr1Map, String> {
    let mut r = Reader::new(bytes);
    let signature = r.read_string()?;
    if !signature.starts_with("BeginMap") {
        return Err(format!(
            "not a Ghost Recon 1 .map file (signature '{signature}', expected 'BeginMapv4.0')"
        ));
    }
    let _create_date = r.read_u32()?;

    let mut materials = Vec::new();
    let mut textures = Vec::new();
    let mut geometries = Vec::new();

    // 1. MaterialList
    if r.remaining() >= 16 {
        let (mat_end, _mn, _sec_name) = r.read_section_header()?;
        let mat_count = r.read_u32()? as usize;
        if mat_count > 10_000 {
            return Err(format!("implausible MaterialList count {mat_count}"));
        }
        for _ in 0..mat_count {
            let (_entry_end, _, name) = r.read_section_header()?;
            let _opacity = r.read_f32()?;
            let _faceted = r.read_u32()?;
            // Ambient (4 floats)
            for _ in 0..4 {
                let _ = r.read_f32()?;
            }
            // Diffuse (4 floats)
            let dr = r.read_f32()?;
            let dg = r.read_f32()?;
            let db = r.read_f32()?;
            let _da = r.read_f32()?;
            // Specular (4 floats) + specular level (f32) + two-sided (u8)
            for _ in 0..4 {
                let _ = r.read_f32()?;
            }
            let _spec_lvl = r.read_f32()?;
            let _two_sided = r.read_u8()?;
            materials.push(Gr1Material {
                name,
                diffuse_rgb: [dr.clamp(0., 1.), dg.clamp(0., 1.), db.clamp(0., 1.)],
            });
        }
        if r.pos + 4 <= mat_end {
            let tex_count = r.read_u32()? as usize;
            if tex_count > 10_000 {
                return Err(format!("implausible Texture count {tex_count}"));
            }
            for _ in 0..tex_count {
                let (_entry_end, _, _name) = r.read_section_header()?;
                let _unk = r.read_u8()?;
                let filename = r.read_string()?;
                let _adv = r.read_u32()?;
                let _tiled = r.read_u32()?;
                let _self_illum = r.read_f32()?;
                textures.push(Gr1Texture { filename });
            }
        }
        r.pos = mat_end;
    }

    // 2. GeometryList
    if r.remaining() >= 16 {
        let (_geo_end, _mn, _sec_name) = r.read_section_header()?;
        let obj_count = r.read_u32()? as usize;
        if obj_count > 10_000 {
            return Err(format!("implausible GeometryList count {obj_count}"));
        }
        for _ in 0..obj_count {
            let (obj_end, kind_mn, name) = r.read_section_header()?;
            let (_sub_end, _, _sub_name) = r.read_section_header()?;
            let _dark_mapped = r.read_u8()?;
            let _cast_shadows = r.read_u8()?;
            let vcount = r.read_u32()? as usize;
            if vcount > 2_000_000 {
                return Err(format!(
                    "implausible vertex count {vcount} in geometry '{name}'"
                ));
            }
            let mut verts = Vec::with_capacity(vcount);
            let mut min = [f32::INFINITY; 3];
            let mut max = [f32::NEG_INFINITY; 3];
            for _ in 0..vcount {
                let x = r.read_f32()?;
                let y = r.read_f32()?;
                let z = r.read_f32()?;
                verts.push([x, y, z]);
                if x.is_finite() && y.is_finite() && z.is_finite() {
                    min[0] = min[0].min(x);
                    min[1] = min[1].min(y);
                    min[2] = min[2].min(z);
                    max[0] = max[0].max(x);
                    max[1] = max[1].max(y);
                    max[2] = max[2].max(z);
                }
            }
            let mut primary_material = None;
            let mut primary_texture = None;
            let mut slabs = Vec::new();
            let mut submeshes = Vec::new();
            if r.pos + 4 <= obj_end {
                let submesh_count = r.read_u32()? as usize;
                let mut clusters: std::collections::BTreeMap<(u8, i32, i32, i32), Gr1Slab> =
                    std::collections::BTreeMap::new();
                for _ in 0..submesh_count {
                    if r.pos + 11 > obj_end {
                        break;
                    }
                    let _m = r.read_u8()?;
                    let _detailed_dark = r.read_u8()?;
                    let detail_tex = r.read_u8()?;
                    let mat_idx = r.read_u32()? as usize;
                    let is_tex = r.read_u32()?;
                    let mat_opt = (mat_idx < materials.len()).then_some(mat_idx);
                    let mut tex_opt = None;
                    let mut detail_tex_opt = None;
                    if is_tex > 0 {
                        let tidx = r.read_u32()? as usize;
                        tex_opt = (tidx < textures.len()).then_some(tidx);
                        if detail_tex != 0 || is_tex > 1 {
                            let didx = r.read_u32()? as usize;
                            detail_tex_opt = (didx < textures.len()).then_some(didx);
                        }
                    }
                    if primary_material.is_none() {
                        primary_material = mat_opt;
                    }
                    if primary_texture.is_none() {
                        primary_texture = tex_opt;
                    }
                    // Skip MAP block (6 * u32 = 24 bytes)
                    if r.pos + 28 > obj_end {
                        break;
                    }
                    let _ = r.read_bytes(24)?;
                    let face_count = r.read_u32()? as usize;
                    let faces_bytes = face_count.saturating_mul(16 + 6 + 6);
                    if r.pos + faces_bytes > obj_end {
                        break;
                    }
                    let mut normals = Vec::with_capacity(face_count);
                    for _ in 0..face_count {
                        let nx = r.read_f32()?;
                        let ny = r.read_f32()?;
                        let nz = r.read_f32()?;
                        let _d = r.read_f32()?;
                        normals.push([nx, ny, nz]);
                    }
                    let mut tris = Vec::with_capacity(face_count);
                    for _ in 0..face_count {
                        let b = r.read_bytes(6)?;
                        tris.push([
                            u16::from_le_bytes([b[0], b[1]]) as usize,
                            u16::from_le_bytes([b[2], b[3]]) as usize,
                            u16::from_le_bytes([b[4], b[5]]) as usize,
                        ]);
                    }
                    let mut tex_tris = Vec::with_capacity(face_count);
                    for _ in 0..face_count {
                        let b = r.read_bytes(6)?;
                        tex_tris.push([
                            u16::from_le_bytes([b[0], b[1]]) as usize,
                            u16::from_le_bytes([b[2], b[3]]) as usize,
                            u16::from_le_bytes([b[4], b[5]]) as usize,
                        ]);
                    }
                    let mut vert_normals: Vec<[f32; 3]> = Vec::new();
                    let mut vert_uvs: Vec<[f32; 2]> = Vec::new();
                    let mut vert_detail_uvs: Vec<[f32; 2]> = Vec::new();
                    if r.pos + 8 <= obj_end {
                        let tvc = r.read_u32()? as usize;
                        let tc = r.read_u32()? as usize;
                        let needed = tvc
                            .saturating_mul(12)
                            .saturating_add(if tc > 0 {
                                tvc.saturating_mul(tc).saturating_mul(8)
                            } else {
                                0
                            })
                            .saturating_add(tvc.saturating_mul(16));
                        if r.pos + needed <= obj_end {
                            vert_normals.reserve(tvc);
                            for _ in 0..tvc {
                                vert_normals.push([r.read_f32()?, r.read_f32()?, r.read_f32()?]);
                            }
                            if tc > 0 {
                                vert_uvs.reserve(tvc);
                                // Darkmapped GR1 rooms with 1 diffuse texture store lightmap UVs in
                                // channel 0 and the actual diffuse texture UVs in channel 1.
                                let use_ch1_only = tc >= 2 && is_tex == 1;
                                let read_both = tc >= 2 && is_tex >= 2 && detail_tex_opt.is_some();
                                if use_ch1_only {
                                    let _ = r.read_bytes(tvc * 8)?;
                                }
                                for _ in 0..tvc {
                                    vert_uvs.push([r.read_f32()?, r.read_f32()?]);
                                }
                                if read_both {
                                    vert_detail_uvs.reserve(tvc);
                                    for _ in 0..tvc {
                                        vert_detail_uvs.push([r.read_f32()?, r.read_f32()?]);
                                    }
                                }
                                let channels_read = if use_ch1_only || read_both { 2 } else { 1 };
                                if tc > channels_read {
                                    let _ = r.read_bytes(tvc * (tc - channels_read) * 8)?;
                                }
                            }
                            // Skip vertex colors (tvc * 16)
                            let _ = r.read_bytes(tvc * 16)?;
                        } else {
                            r.pos = obj_end;
                        }
                    }

                    // Capture real unrolled submesh geometry (with UVs and normals) for .glb / trimesh export.
                    if kind_mn == 4 && !tris.is_empty() {
                        let has_detail = !vert_detail_uvs.is_empty() && detail_tex_opt.is_some();
                        let mut sm_pos = Vec::with_capacity(tris.len() * 3);
                        let mut sm_norm = Vec::with_capacity(tris.len() * 3);
                        let mut sm_uv = Vec::with_capacity(tris.len() * 3);
                        let mut sm_duv = if has_detail {
                            Vec::with_capacity(tris.len() * 3)
                        } else {
                            Vec::new()
                        };
                        let mut sm_idx = Vec::with_capacity(tris.len());
                        for (fi, (tri, ttri)) in tris.iter().zip(tex_tris.iter()).enumerate() {
                            let (Some(&a), Some(&b), Some(&c)) =
                                (verts.get(tri[0]), verts.get(tri[1]), verts.get(tri[2]))
                            else {
                                continue;
                            };
                            if !(a.iter().all(|v| v.is_finite())
                                && b.iter().all(|v| v.is_finite())
                                && c.iter().all(|v| v.is_finite()))
                            {
                                continue;
                            }
                            let fn_def = normals.get(fi).copied().unwrap_or([0., 0., 1.]);
                            let base_v = sm_pos.len() as u32;
                            for (corner_i, pos) in [a, b, c].into_iter().enumerate() {
                                let ti = ttri[corner_i];
                                let nm = vert_normals.get(ti).copied().unwrap_or(fn_def);
                                let uv = vert_uvs.get(ti).copied().unwrap_or([0., 0.]);
                                sm_pos.push(pos);
                                sm_norm.push(nm);
                                sm_uv.push([uv[0], uv[1]]);
                                if has_detail {
                                    let duv = vert_detail_uvs.get(ti).copied().unwrap_or([0., 0.]);
                                    sm_duv.push([duv[0], duv[1]]);
                                }
                            }
                            sm_idx.push([base_v, base_v + 1, base_v + 2]);
                        }
                        if !sm_idx.is_empty() {
                            submeshes.push(Gr1Submesh {
                                positions: sm_pos,
                                normals: sm_norm,
                                uvs: sm_uv,
                                detail_uvs: has_detail.then_some(sm_duv),
                                indices: sm_idx,
                                material_index: mat_opt,
                                texture_index: tex_opt,
                                detail_texture_index: detail_tex_opt,
                            });
                        }
                    }

                    // Decompose room faces (MN == 4) into coplanar wall & floor slabs.
                    if kind_mn == 4 {
                        for (tri, n) in tris.iter().zip(normals.iter()) {
                            let (Some(&a), Some(&b), Some(&c)) =
                                (verts.get(tri[0]), verts.get(tri[1]), verts.get(tri[2]))
                            else {
                                continue;
                            };
                            let cx = (a[0] + b[0] + c[0]) / 3.0;
                            let cy = (a[1] + b[1] + c[1]) / 3.0;
                            let cz = (a[2] + b[2] + c[2]) / 3.0;
                            if !(cx.is_finite() && cy.is_finite() && cz.is_finite()) {
                                continue;
                            }
                            let tmin = [
                                a[0].min(b[0]).min(c[0]),
                                a[1].min(b[1]).min(c[1]),
                                a[2].min(b[2]).min(c[2]),
                            ];
                            let tmax = [
                                a[0].max(b[0]).max(c[0]),
                                a[1].max(b[1]).max(c[1]),
                                a[2].max(b[2]).max(c[2]),
                            ];
                            let (key, is_floor) = if n[0].abs() >= 0.7 {
                                (
                                    (
                                        0u8,
                                        (cx * 2.0).round() as i32,
                                        (cy / 10.0).floor() as i32,
                                        (cz / 6.0).floor() as i32,
                                    ),
                                    false,
                                )
                            } else if n[1].abs() >= 0.7 {
                                (
                                    (
                                        1u8,
                                        (cy * 2.0).round() as i32,
                                        (cx / 10.0).floor() as i32,
                                        (cz / 6.0).floor() as i32,
                                    ),
                                    false,
                                )
                            } else if n[2].abs() >= 0.7 {
                                (
                                    (
                                        2u8,
                                        (cz * 2.0).round() as i32,
                                        (cx / 10.0).floor() as i32,
                                        (cy / 10.0).floor() as i32,
                                    ),
                                    true,
                                )
                            } else {
                                continue;
                            };
                            clusters
                                .entry(key)
                                .and_modify(|slab| {
                                    for k in 0..3 {
                                        slab.min[k] = slab.min[k].min(tmin[k]);
                                        slab.max[k] = slab.max[k].max(tmax[k]);
                                    }
                                })
                                .or_insert(Gr1Slab {
                                    min: tmin,
                                    max: tmax,
                                    material_index: mat_opt,
                                    texture_index: tex_opt,
                                    is_floor,
                                });
                        }
                    }
                }
                slabs.extend(clusters.into_values());
            }
            if vcount > 0 && min[0].is_finite() {
                geometries.push(Gr1Geometry {
                    name,
                    kind_mn,
                    min,
                    max,
                    primary_material,
                    primary_texture,
                    slabs,
                    submeshes,
                });
            }
            r.pos = obj_end;
        }
    }

    Ok(Gr1Map {
        signature,
        materials,
        textures,
        geometries,
    })
}

fn xml_tag_value(text: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = text.find(&open)? + open.len();
    let end = text[start..].find(&close)? + start;
    Some(text[start..end].trim().to_owned())
}

pub fn parse_gr1_env(text: &str) -> Gr1Env {
    let mut fog_near = None;
    let mut fog_far = None;
    let mut fog_color = None;
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with("<Fog ") {
            fog_near = xml_attr(t, "Near").and_then(|s| s.parse::<f32>().ok());
            fog_far = xml_attr(t, "Far").and_then(|s| s.parse::<f32>().ok());
            let r = xml_attr(t, "Red").and_then(|s| s.parse::<u32>().ok());
            let g = xml_attr(t, "Green").and_then(|s| s.parse::<u32>().ok());
            let b = xml_attr(t, "Blue").and_then(|s| s.parse::<u32>().ok());
            if let (Some(r), Some(g), Some(b)) = (r, g, b) {
                fog_color = Some(((r & 0xff) << 16) | ((g & 0xff) << 8) | (b & 0xff));
            }
        }
    }
    Gr1Env {
        map_file: xml_tag_value(text, "MapFileName"),
        skybox_file: xml_tag_value(text, "SkyboxFileName"),
        command_map_bitmap: xml_tag_value(text, "CMBitmap"),
        fog_near,
        fog_far,
        fog_color,
    }
}

pub fn resolve_env_map_path(env_path: &Path, env: &Gr1Env) -> Option<PathBuf> {
    let rel = env.map_file.as_deref()?;
    let normalized = rel.replace('\\', "/");
    let parent = env_path.parent().unwrap_or_else(|| Path::new("."));
    let direct = parent.join(&normalized);
    if direct.exists() {
        return Some(direct);
    }
    let file_name = Path::new(&normalized).file_name()?;
    let sibling = parent.join(file_name);
    if sibling.exists() {
        return Some(sibling);
    }
    Some(direct)
}

fn xml_attr(line: &str, attr: &str) -> Option<String> {
    let idx = line.find(attr)?;
    let rest = &line[idx + attr.len()..];
    let eq = rest.find('=')?;
    let after_eq = rest[eq + 1..].trim_start();
    let quote = after_eq.as_bytes().first().copied()?;
    if quote != b'"' && quote != b'\'' {
        return None;
    }
    let inner = &after_eq[1..];
    let end = inner.find(quote as char)?;
    Some(inner[..end].to_owned())
}

fn parse_semicolon_vec3(raw: &str) -> Option<[f32; 3]> {
    let mut parts = raw
        .split(';')
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.trim().parse::<f32>().ok());
    Some([parts.next()??, parts.next()??, parts.next()??])
}

/// Extract spawn/base/point zones from a GR1 `.mis` XML mission file.
pub fn parse_gr1_mission_zones(text: &str) -> Vec<Gr1Zone> {
    let mut zones = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with("<Zone ") {
            continue;
        }
        let Some(name) = xml_attr(trimmed, "Name") else {
            continue;
        };
        let Some(p0) = xml_attr(trimmed, "Pos0").and_then(|s| parse_semicolon_vec3(&s)) else {
            continue;
        };
        let p1 = xml_attr(trimmed, "Pos1")
            .and_then(|s| parse_semicolon_vec3(&s))
            .unwrap_or(p0);
        let center = [
            0.5 * (p0[0] + p1[0]),
            0.5 * (p0[1] + p1[1]),
            0.5 * (p0[2] + p1[2]),
        ];
        let yaw_rad = xml_attr(trimmed, "Facing")
            .and_then(|s| s.trim().parse::<f32>().ok())
            .unwrap_or(0.);
        zones.push(Gr1Zone {
            name,
            center,
            yaw_rad,
        });
    }
    zones
}

#[cfg(test)]
pub fn build_synthetic_gr1_map_bytes() -> Vec<u8> {
    fn push_str(out: &mut Vec<u8>, s: &str) {
        let bytes = s.as_bytes();
        out.extend_from_slice(&((bytes.len() + 1) as u32).to_le_bytes());
        out.extend_from_slice(bytes);
        out.push(0);
    }
    fn push_section(out: &mut Vec<u8>, mn: u32, ver: u32, name: &str, body: &[u8]) {
        out.extend_from_slice(&(body.len() as u32).to_le_bytes());
        out.extend_from_slice(&mn.to_le_bytes());
        push_str(out, "Version");
        out.extend_from_slice(&ver.to_le_bytes());
        push_str(out, name);
        out.extend_from_slice(body);
    }

    let mut out = Vec::new();
    push_str(&mut out, "BeginMapv4.0");
    out.extend_from_slice(&1_002_297_027u32.to_le_bytes());

    // MaterialList: 1 concrete material + 1 texture
    let mut mat_body = Vec::new();
    mat_body.extend_from_slice(&1u32.to_le_bytes()); // 1 material
    let mut m0 = Vec::new();
    m0.extend_from_slice(&1.0f32.to_le_bytes()); // opacity
    m0.extend_from_slice(&0u32.to_le_bytes()); // faceted
    for _ in 0..4 {
        m0.extend_from_slice(&0.5f32.to_le_bytes()); // ambient
    }
    for v in [0.6f32, 0.55, 0.48, 1.0] {
        m0.extend_from_slice(&v.to_le_bytes()); // diffuse
    }
    for _ in 0..4 {
        m0.extend_from_slice(&0.1f32.to_le_bytes()); // specular
    }
    m0.extend_from_slice(&0.0f32.to_le_bytes());
    m0.push(0);
    push_section(&mut mat_body, 2, 2, "concrete_wall", &m0);

    mat_body.extend_from_slice(&1u32.to_le_bytes()); // 1 texture
    let mut t0 = Vec::new();
    t0.push(0);
    push_str(&mut t0, "stone_wall.rsb");
    t0.extend_from_slice(&0u32.to_le_bytes());
    t0.extend_from_slice(&0u32.to_le_bytes());
    t0.extend_from_slice(&0.0f32.to_le_bytes());
    push_section(&mut mat_body, 38, 2, "Texture0", &t0);

    push_section(&mut out, 8, 3, "MaterialList", &mat_body);

    // GeometryList: 1 ground room + 1 cover wall + 1 tree prop
    let mut geo_body = Vec::new();
    geo_body.extend_from_slice(&3u32.to_le_bytes());

    let push_geo = |dst: &mut Vec<u8>, mn: u32, name: &str, pts: &[[f32; 3]]| {
        let mut obj = Vec::new();
        push_section(&mut obj, mn, 8, name, &[]);
        obj.push(1); // dark_mapped
        obj.push(1); // cast_shadows
        obj.extend_from_slice(&(pts.len() as u32).to_le_bytes());
        for p in pts {
            for c in p {
                obj.extend_from_slice(&c.to_le_bytes());
            }
        }
        if name == "1_ground" {
            // The same bitmap is a detail layer on one face and an
            // ordinary diffuse colour on the next (#543).
            obj.extend_from_slice(&2u32.to_le_bytes());
            for (channels, triangle) in [(2u32, [0u16, 1, 2]), (1, [0, 2, 3])] {
                obj.extend_from_slice(&[1, 0, 0]);
                obj.extend_from_slice(&0u32.to_le_bytes()); // material
                obj.extend_from_slice(&channels.to_le_bytes());
                obj.extend_from_slice(&[0; 4].repeat(channels as usize)); // texture 0
                obj.extend_from_slice(&[0; 24]); // mapping
                obj.extend_from_slice(&1u32.to_le_bytes()); // one face
                for c in [0f32, 0., 1., 0.] {
                    obj.extend_from_slice(&c.to_le_bytes());
                }
                for i in triangle.into_iter().chain([0, 1, 2]) {
                    obj.extend_from_slice(&i.to_le_bytes());
                }
                obj.extend_from_slice(&3u32.to_le_bytes()); // texture vertices
                obj.extend_from_slice(&channels.to_le_bytes());
                for c in [0f32, 0., 1.].repeat(3) {
                    obj.extend_from_slice(&c.to_le_bytes());
                }
                for c in [0f32, 0., 0., 1., 1., 1.].repeat(channels as usize) {
                    obj.extend_from_slice(&c.to_le_bytes());
                }
                obj.extend_from_slice(&[0; 3 * 16]); // vertex colours
            }
        } else {
            obj.extend_from_slice(&0u32.to_le_bytes());
        }
        push_section(dst, mn, 8, name, &obj);
    };

    push_geo(
        &mut geo_body,
        4,
        "1_ground",
        &[
            [-20., -20., 0.],
            [20., -20., 0.],
            [20., 20., 0.],
            [-20., 20., 0.],
        ],
    );
    push_geo(
        &mut geo_body,
        4,
        "2_wall",
        &[[-3., -0.25, 0.2], [3., 0.25, 2.4]],
    );
    push_geo(
        &mut geo_body,
        35,
        "++1_pine",
        &[[9., 9., 0.2], [11., 11., 7.0]],
    );

    push_section(&mut out, 7, 1, "GeometryList", &geo_body);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_synthetic_beginmap_v4_binary_and_mission_zones() {
        let bytes = build_synthetic_gr1_map_bytes();
        let map = parse_gr1_map(&bytes).expect("parse synthetic BeginMapv4.0");
        assert_eq!(map.signature, "BeginMapv4.0");
        assert_eq!(map.materials.len(), 1);
        assert_eq!(map.textures.len(), 1);
        assert_eq!(map.textures[0].filename, "stone_wall.rsb");
        assert_eq!(map.geometries.len(), 3);
        assert_eq!(map.geometries[1].name, "2_wall");
        assert_eq!(map.geometries[2].kind_mn, 35);

        let mis = r#"
<ZoneList>
  <Zone IgorId = "6" Name = "Map Base 00" Pos0 = "10.0;10.0;0.5;" Pos1 = "12.0;12.0;0.5;" Facing = "1.5" />
  <Zone IgorId = "7" Name = "Map Base 01" Pos0 = "-10.0;10.0;0.5;" Pos1 = "-12.0;12.0;0.5;" Facing = "0.0" />
</ZoneList>
"#;
        let zones = parse_gr1_mission_zones(mis);
        assert_eq!(zones.len(), 2);
        assert_eq!(zones[0].name, "Map Base 00");
        assert!((zones[0].center[0] - 11.0).abs() < 1e-4);
    }
}
