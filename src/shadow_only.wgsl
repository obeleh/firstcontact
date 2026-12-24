// The local soldier's body casts its shadow but never shows in the
// first-person view (#343): every fragment of the main pass is discarded.
@fragment
fn fragment() -> @location(0) vec4<f32> {
    discard;
    return vec4<f32>(0.0);
}
