// SiliconUI Dual-Filter Kawase Blur + SDF Rounded Glass (OpenGL 3.3 Core / Linux Native)
#version 330 core

in vec2 vUv;
out vec4 FragColor;

uniform sampler2D uTex0;
uniform vec4 uKawase;    // (inv_w, inv_h, offset, 0)
uniform vec4 uRect;      // (x, y, w, h)
uniform vec4 uRadii;     // (tl, tr, br, bl)
uniform vec4 uScreen;    // (screen_w, screen_h, saturate, brightness)
uniform vec4 uTint;      // (r, g, b, a)
uniform vec4 uExtra;     // (noise_alpha, 0, 0, 0)

#ifdef PASS_KAWASE_DOWN
void main() {
    vec2 hp = uKawase.xy * 0.5 * uKawase.z;
    vec4 sum = texture(uTex0, vUv) * 4.0;
    sum += texture(uTex0, vUv + vec2(-hp.x, -hp.y));
    sum += texture(uTex0, vUv + vec2( hp.x, -hp.y));
    sum += texture(uTex0, vUv + vec2(-hp.x,  hp.y));
    sum += texture(uTex0, vUv + vec2( hp.x,  hp.y));
    FragColor = vec4(sum.rgb / 8.0, 1.0);
}
#endif

#ifdef PASS_KAWASE_UP
void main() {
    vec2 hp = uKawase.xy * 0.5 * uKawase.z;
    vec4 sum = vec4(0.0);
    sum += texture(uTex0, vUv + vec2(-hp.x * 2.0, 0.0));
    sum += texture(uTex0, vUv + vec2(-hp.x,  hp.y)) * 2.0;
    sum += texture(uTex0, vUv + vec2(0.0,  hp.y * 2.0));
    sum += texture(uTex0, vUv + vec2( hp.x,  hp.y)) * 2.0;
    sum += texture(uTex0, vUv + vec2( hp.x * 2.0, 0.0));
    sum += texture(uTex0, vUv + vec2( hp.x, -hp.y)) * 2.0;
    sum += texture(uTex0, vUv + vec2(0.0, -hp.y * 2.0));
    sum += texture(uTex0, vUv + vec2(-hp.x, -hp.y)) * 2.0;
    FragColor = vec4(sum.rgb / 12.0, 1.0);
}
#endif

#ifdef PASS_GLASS
float sdRoundedBox(vec2 p, vec2 hs, vec4 r) {
    float rad = (p.x > 0.0) ? ((p.y > 0.0) ? r.z : r.y) : ((p.y > 0.0) ? r.w : r.x);
    rad = min(rad, min(hs.x, hs.y));
    vec2 q = abs(p) - hs + rad;
    return min(max(q.x, q.y), 0.0) + length(max(q, 0.0)) - rad;
}
void main() {
    vec2 px = vec2(vUv.x, 1.0 - vUv.y) * uScreen.xy;
    vec2 hs = uRect.zw * 0.5;
    float dist = sdRoundedBox(px - (uRect.xy + hs), hs, uRadii);
    float mask = clamp(0.5 - dist, 0.0, 1.0);
    if (mask <= 0.001) discard;
    vec3 col = texture(uTex0, vUv).rgb * uScreen.w;
    float luma = dot(col, vec3(0.2126, 0.7152, 0.0722));
    col = mix(vec3(luma), col, uScreen.z);
    col = mix(col, uTint.rgb, uTint.a);
    FragColor = vec4(clamp(col, 0.0, 1.0), mask);
}
#endif

#ifdef PASS_COMPOSITE
void main() {
    FragColor = texture(uTex0, vec2(vUv.x, 1.0 - vUv.y));
}
#endif
