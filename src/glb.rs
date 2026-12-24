//! Pure-Rust, zero-dependency glTF 2.0 binary (`.glb`) writer for exporting
//! converted visual map meshes with embedded PNG textures (Issue #56 / #65).

use serde_json::json;

#[derive(Debug, Clone)]
pub struct GlbMaterial {
    pub name: String,
    pub base_color: [f32; 4],
    pub roughness: f32,
    pub png_bytes: Option<Vec<u8>>,
    pub ktx2_bytes: Option<Vec<u8>>,
    pub alpha_mask: bool,
    pub double_sided: bool,
}

#[derive(Debug, Clone)]
pub struct GlbPrimitive {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub colors: Option<Vec<[f32; 4]>>,
    pub indices: Vec<u32>,
    pub material: usize,
}

fn pad4(buf: &mut Vec<u8>, byte: u8) {
    while !buf.len().is_multiple_of(4) {
        buf.push(byte);
    }
}

fn push_view(
    bin: &mut Vec<u8>,
    views: &mut Vec<serde_json::Value>,
    bytes: &[u8],
    target: Option<u32>,
) -> usize {
    pad4(bin, 0);
    let offset = bin.len();
    bin.extend_from_slice(bytes);
    let idx = views.len();
    let mut v = json!({
        "buffer": 0,
        "byteOffset": offset,
        "byteLength": bytes.len(),
    });
    if let Some(t) = target {
        v["target"] = json!(t);
    }
    views.push(v);
    idx
}

pub fn encode_glb(
    materials: &[GlbMaterial],
    primitives: &[GlbPrimitive],
) -> Result<Vec<u8>, String> {
    if primitives.is_empty() {
        return Err("cannot encode empty .glb (no primitives)".to_owned());
    }

    let mut bin: Vec<u8> = Vec::new();
    let mut buffer_views: Vec<serde_json::Value> = Vec::new();
    let mut accessors: Vec<serde_json::Value> = Vec::new();
    let mut images: Vec<serde_json::Value> = Vec::new();
    let mut textures: Vec<serde_json::Value> = Vec::new();
    let mut gltf_materials: Vec<serde_json::Value> = Vec::new();
    let mut gltf_primitives: Vec<serde_json::Value> = Vec::new();

    // 1. Materials + embedded PNG or GPU-compressed KTX2 images (#128).
    let mut uses_ktx2 = false;
    for mat in materials {
        let mut pbr = json!({
            "baseColorFactor": mat.base_color,
            "metallicFactor": 0.0,
            "roughnessFactor": mat.roughness.clamp(0.05, 1.0),
        });
        if let Some(ktx2) = &mat.ktx2_bytes {
            uses_ktx2 = true;
            let bv = push_view(&mut bin, &mut buffer_views, ktx2, None);
            let img_idx = images.len();
            images.push(json!({
                "bufferView": bv,
                "mimeType": "image/ktx2",
            }));
            let tex_idx = textures.len();
            textures.push(json!({
                "sampler": 0,
                "extensions": {
                    "KHR_texture_basisu": { "source": img_idx }
                }
            }));
            pbr["baseColorTexture"] = json!({ "index": tex_idx });
        } else if let Some(png) = &mat.png_bytes {
            let bv = push_view(&mut bin, &mut buffer_views, png, None);
            let img_idx = images.len();
            images.push(json!({
                "bufferView": bv,
                "mimeType": "image/png",
            }));
            let tex_idx = textures.len();
            textures.push(json!({
                "sampler": 0,
                "source": img_idx,
            }));
            pbr["baseColorTexture"] = json!({ "index": tex_idx });
        }
        let mut m = json!({
            "name": mat.name,
            "pbrMetallicRoughness": pbr,
            "doubleSided": mat.double_sided,
        });
        if mat.alpha_mask {
            m["alphaMode"] = json!("MASK");
            m["alphaCutoff"] = json!(0.45);
        }
        gltf_materials.push(m);
    }

    // 2. Geometry primitives.
    for prim in primitives {
        if prim.positions.is_empty() || prim.indices.is_empty() {
            continue;
        }
        let n = prim.positions.len();
        let mut min = [f32::INFINITY; 3];
        let mut max = [f32::NEG_INFINITY; 3];
        let mut pos_bytes = Vec::with_capacity(n * 12);
        for p in &prim.positions {
            for k in 0..3 {
                min[k] = min[k].min(p[k]);
                max[k] = max[k].max(p[k]);
                pos_bytes.extend_from_slice(&p[k].to_le_bytes());
            }
        }
        let pos_bv = push_view(&mut bin, &mut buffer_views, &pos_bytes, Some(34962));
        let pos_acc = accessors.len();
        accessors.push(json!({
            "bufferView": pos_bv,
            "componentType": 5126, // FLOAT
            "count": n,
            "type": "VEC3",
            "min": min,
            "max": max,
        }));

        let mut norm_bytes = Vec::with_capacity(n * 12);
        for nm in &prim.normals {
            for c in nm {
                norm_bytes.extend_from_slice(&c.to_le_bytes());
            }
        }
        let norm_bv = push_view(&mut bin, &mut buffer_views, &norm_bytes, Some(34962));
        let norm_acc = accessors.len();
        accessors.push(json!({
            "bufferView": norm_bv,
            "componentType": 5126,
            "count": n,
            "type": "VEC3",
        }));

        let mut uv_bytes = Vec::with_capacity(n * 8);
        for uv in &prim.uvs {
            uv_bytes.extend_from_slice(&uv[0].to_le_bytes());
            uv_bytes.extend_from_slice(&uv[1].to_le_bytes());
        }
        let uv_bv = push_view(&mut bin, &mut buffer_views, &uv_bytes, Some(34962));
        let uv_acc = accessors.len();
        accessors.push(json!({
            "bufferView": uv_bv,
            "componentType": 5126,
            "count": n,
            "type": "VEC2",
        }));

        let mut idx_bytes = Vec::with_capacity(prim.indices.len() * 4);
        for &idx in &prim.indices {
            idx_bytes.extend_from_slice(&idx.to_le_bytes());
        }
        let idx_bv = push_view(&mut bin, &mut buffer_views, &idx_bytes, Some(34963));
        let idx_acc = accessors.len();
        accessors.push(json!({
            "bufferView": idx_bv,
            "componentType": 5125, // UNSIGNED_INT
            "count": prim.indices.len(),
            "type": "SCALAR",
        }));

        let mut attrs = json!({
            "POSITION": pos_acc,
            "NORMAL": norm_acc,
            "TEXCOORD_0": uv_acc,
        });
        if let Some(cols) = &prim.colors
            && cols.len() == n
        {
            let mut col_bytes = Vec::with_capacity(n * 16);
            for c in cols {
                for v in c {
                    col_bytes.extend_from_slice(&v.to_le_bytes());
                }
            }
            let col_bv = push_view(&mut bin, &mut buffer_views, &col_bytes, Some(34962));
            let col_acc = accessors.len();
            accessors.push(json!({
                "bufferView": col_bv,
                "componentType": 5126,
                "count": n,
                "type": "VEC4",
            }));
            attrs["COLOR_0"] = json!(col_acc);
        }

        gltf_primitives.push(json!({
            "attributes": attrs,
            "indices": idx_acc,
            "material": prim.material.min(gltf_materials.len().saturating_sub(1)),
        }));
    }

    pad4(&mut bin, 0);

    let mut root = json!({
        "asset": { "version": "2.0", "generator": "fc-map-convert" },
        "scene": 0,
        "scenes": [{ "nodes": [0] }],
        "nodes": [{ "mesh": 0, "name": "MapVisualRoot" }],
        "meshes": [{ "name": "MapVisualMesh", "primitives": gltf_primitives }],
        "materials": gltf_materials,
        "buffers": [{ "byteLength": bin.len() }],
        "bufferViews": buffer_views,
        "accessors": accessors,
    });
    if !images.is_empty() {
        root["images"] = json!(images);
        root["textures"] = json!(textures);
        root["samplers"] = json!([{
            "magFilter": 9729, // LINEAR
            "minFilter": 9987, // LINEAR_MIPMAP_LINEAR
            "wrapS": 10497,    // REPEAT
            "wrapT": 10497,    // REPEAT
        }]);
    }
    if uses_ktx2 {
        root["extensionsUsed"] = json!(["KHR_texture_basisu"]);
        root["extensionsRequired"] = json!(["KHR_texture_basisu"]);
    }

    let mut json_bytes =
        serde_json::to_vec(&root).map_err(|e| format!("failed to serialize glTF JSON: {e}"))?;
    pad4(&mut json_bytes, b' ');

    let total_len = 12 + 8 + json_bytes.len() + 8 + bin.len();
    let mut out = Vec::with_capacity(total_len);
    // GLB header
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total_len as u32).to_le_bytes());
    // JSON chunk
    out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x4E4F_534Au32.to_le_bytes()); // "JSON"
    out.extend_from_slice(&json_bytes);
    // BIN chunk
    out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x004E_4942u32.to_le_bytes()); // "BIN\0"
    out.extend_from_slice(&bin);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_valid_glb_with_embedded_png_texture() {
        let png = crate::rsb::encode_png_rgba(2, 2, &[255; 16]);
        let mats = vec![GlbMaterial {
            name: "test_stone".into(),
            base_color: [1., 1., 1., 1.],
            roughness: 0.9,
            png_bytes: Some(png),
            ktx2_bytes: None,
            alpha_mask: false,
            double_sided: true,
        }];
        let prims = vec![GlbPrimitive {
            positions: vec![[0., 0., 0.], [2., 0., 0.], [0., 0., -2.]],
            normals: vec![[0., 1., 0.]; 3],
            uvs: vec![[0., 0.], [1., 0.], [0., 1.]],
            colors: None,
            indices: vec![0, 1, 2],
            material: 0,
        }];
        let glb = encode_glb(&mats, &prims).expect("encode glb");
        assert_eq!(&glb[0..4], b"glTF");
        assert_eq!(u32::from_le_bytes(glb[4..8].try_into().unwrap()), 2);
        assert_eq!(
            u32::from_le_bytes(glb[8..12].try_into().unwrap()) as usize,
            glb.len()
        );
    }

    #[test]
    fn encodes_valid_glb_with_embedded_ktx2_texture() {
        let ktx2 = crate::ktx2_enc::encode_rgba8_to_ktx2_bc3(&[180; 64 * 4], 8, 8, false).unwrap();
        let mats = vec![GlbMaterial {
            name: "test_ktx2".into(),
            base_color: [1., 1., 1., 1.],
            roughness: 0.9,
            png_bytes: None,
            ktx2_bytes: Some(ktx2),
            alpha_mask: false,
            double_sided: true,
        }];
        let prims = vec![GlbPrimitive {
            positions: vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]],
            normals: vec![[0., 0., 1.]; 3],
            uvs: vec![[0., 0.], [1., 0.], [0., 1.]],
            colors: None,
            indices: vec![0, 1, 2],
            material: 0,
        }];
        let glb = encode_glb(&mats, &prims).expect("encode ktx2 glb");
        assert_eq!(&glb[..4], b"glTF");
        let jlen = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
        let doc: serde_json::Value = serde_json::from_slice(&glb[20..20 + jlen]).unwrap();
        assert_eq!(doc["images"][0]["mimeType"], "image/ktx2");
        assert_eq!(doc["extensionsUsed"][0], "KHR_texture_basisu");
    }
}
