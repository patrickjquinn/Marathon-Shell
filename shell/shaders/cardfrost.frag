#version 440

layout(location = 0) in vec2 qt_TexCoord0;
layout(location = 0) out vec4 fragColor;

layout(std140, binding = 0) uniform buf {
    mat4 qt_Matrix;
    float qt_Opacity;
    vec2 size;
    float radius;
    float light;
    // Over 1 lifts the colour that shows through.
    float saturation;
    // The luma a white page comes down to (up from black, on a light ambience).
    float ceiling;
    // The luma that comes out at half the ceiling: lower lifts dark apps more.
    float halfway;
    vec4 tint;
    // One texel of the frost.
    vec2 texel;
};

layout(binding = 1) uniform sampler2D source;

float noise(vec2 p)
{
    return fract(52.9829189 * fract(dot(p, vec2(0.06711056, 0.00583715))));
}

void main()
{
    const vec3 rec709 = vec3(0.2126, 0.7152, 0.0722);
    // A round reach over the texels: drawn straight up, the blur kept the
    // square edges of its smallest step.
    vec2 uv = qt_TexCoord0;
    vec2 h = texel * 0.75;
    vec3 c = texture(source, uv).rgb * 2.0;
    c += texture(source, uv + vec2(h.x, h.y)).rgb;
    c += texture(source, uv + vec2(-h.x, h.y)).rgb;
    c += texture(source, uv + vec2(h.x, -h.y)).rgb;
    c += texture(source, uv + vec2(-h.x, -h.y)).rgb;
    c += texture(source, uv + vec2(texel.x * 1.5, 0.0)).rgb * 0.5;
    c += texture(source, uv - vec2(texel.x * 1.5, 0.0)).rgb * 0.5;
    c += texture(source, uv + vec2(0.0, texel.y * 1.5)).rgb * 0.5;
    c += texture(source, uv - vec2(0.0, texel.y * 1.5)).rgb * 0.5;
    c /= 8.0;
    c = clamp(mix(vec3(dot(c, rec709)), c, saturation), 0.0, 1.0);

    // Worked as darkness on a light ambience: the same curve then lightens.
    if (light > 0.5)
        c = 1.0 - c;
    // Marathon's apps are close to black and a web page is white. Dimming both
    // alike left the one invisible or the other glaring.
    float l = dot(c, rec709);
    c = min(c * ceiling / (l + halfway), vec3(ceiling * 1.5));
    if (light > 0.5)
        c = 1.0 - c;
    else
        c += tint.rgb * 0.3;
    c += (noise(gl_FragCoord.xy) - 0.5) / 255.0;

    vec2 edge = abs(qt_TexCoord0 * size - size * 0.5) - (size * 0.5 - radius);
    float outside = length(max(edge, vec2(0.0))) - radius;
    fragColor = vec4(clamp(c, 0.0, 1.0), 1.0) * (clamp(0.5 - outside, 0.0, 1.0) * qt_Opacity);
}
