// SiliconUI Dual-Filter Kawase Blur + SDF Rounded Glass + Premultiplied Composite
// Target: Direct3D 9 Shader Model 3.0 (vs_3_0 / ps_3_0)

sampler2D sTex0 : register(s0);

// c0: (inv_w, inv_h, offset, unused) for Kawase
float4 cKawase : register(c0);

// Glass parameters (pixel shader)
// c0: (rect_x, rect_y, rect_w, rect_h) in pixels
// c1: (rad_tl, rad_tr, rad_br, rad_bl) in pixels
// c2: (screen_w, screen_h, saturate, brightness)
// c3: (tint_r, tint_g, tint_b, tint_a) straight alpha sRGB 0..1
// c4: (noise_alpha, blur_mix, unused, unused)
float4 cRect   : register(c0);
float4 cRadii  : register(c1);
float4 cScreen : register(c2);
float4 cTint   : register(c3);
float4 cExtra  : register(c4);

struct VS_IN {
    float3 pos : POSITION;
    float2 uv  : TEXCOORD0;
};

struct VS_OUT {
    float4 pos : POSITION;
    float2 uv  : TEXCOORD0;
};

VS_OUT VS_Screen(VS_IN input) {
    VS_OUT o;
    o.pos = float4(input.pos.xy, 0.0, 1.0);
    o.uv = input.uv;
    return o;
}

float4 PS_KawaseDown(VS_OUT input) : COLOR0 {
    float2 hp = cKawase.xy * 0.5 * cKawase.z;
    float4 sum = tex2D(sTex0, input.uv) * 4.0;
    sum += tex2D(sTex0, input.uv + float2(-hp.x, -hp.y));
    sum += tex2D(sTex0, input.uv + float2( hp.x, -hp.y));
    sum += tex2D(sTex0, input.uv + float2(-hp.x,  hp.y));
    sum += tex2D(sTex0, input.uv + float2( hp.x,  hp.y));
    return float4((sum.rgb / 8.0), 1.0);
}

float4 PS_KawaseUp(VS_OUT input) : COLOR0 {
    float2 hp = cKawase.xy * 0.5 * cKawase.z;
    float4 sum = 0;
    sum += tex2D(sTex0, input.uv + float2(-hp.x * 2.0, 0.0));
    sum += tex2D(sTex0, input.uv + float2(-hp.x,  hp.y)) * 2.0;
    sum += tex2D(sTex0, input.uv + float2(0.0,  hp.y * 2.0));
    sum += tex2D(sTex0, input.uv + float2( hp.x,  hp.y)) * 2.0;
    sum += tex2D(sTex0, input.uv + float2( hp.x * 2.0, 0.0));
    sum += tex2D(sTex0, input.uv + float2( hp.x, -hp.y)) * 2.0;
    sum += tex2D(sTex0, input.uv + float2(0.0, -hp.y * 2.0));
    sum += tex2D(sTex0, input.uv + float2(-hp.x, -hp.y)) * 2.0;
    return float4((sum.rgb / 12.0), 1.0);
}

float sdRoundedBox(float2 p, float2 halfSize, float4 r) {
    // r: (tl, tr, br, bl)
    float rad = (p.x > 0.0) ? ((p.y > 0.0) ? r.z : r.y) : ((p.y > 0.0) ? r.w : r.x);
    rad = min(rad, min(halfSize.x, halfSize.y));
    float2 q = abs(p) - halfSize + rad;
    return min(max(q.x, q.y), 0.0) + length(max(q, 0.0)) - rad;
}

float hash12(float2 p) {
    float3 p3 = frac(float3(p.xyx) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return frac((p3.x + p3.y) * p3.z);
}

float4 PS_GlassMask(VS_OUT input) : COLOR0 {
    float2 px = input.uv * cScreen.xy;
    float2 halfSize = cRect.zw * 0.5;
    float2 center = cRect.xy + halfSize;
    float dist = sdRoundedBox(px - center, halfSize, cRadii);

    // 1. Inside rounded glass panel: smooth AA edge + Dual-Kawase 3D blur + translucent tint
    float mask = saturate(0.5 - dist);
    if (mask > 0.001) {
        float3 col = tex2D(sTex0, input.uv).rgb;
        col *= cScreen.w;
        float luma = dot(col, float3(0.2126, 0.7152, 0.0722));
        col = lerp(float3(luma, luma, luma), col, cScreen.z);
        col = lerp(col, cTint.rgb, cTint.a);
        if (cExtra.x > 0.0005) {
            float n = hash12(floor(px)) - 0.5;
            col += n * cExtra.x;
        }
        return float4(saturate(col), mask);
    }

    // No outer drop shadow (clean crisp glass edge)
    discard;
    return float4(0.0, 0.0, 0.0, 0.0);
}

float4 PS_Composite(VS_OUT input) : COLOR0 {
    // Premultiplied RGBA UI surface
    return tex2D(sTex0, input.uv);
}
