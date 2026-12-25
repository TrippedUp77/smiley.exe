cbuffer Controls : register(b0) { float brightness; float saturation; };
Texture2D<float4> picture : register(t0);
float4 vertex(uint i : SV_VertexID) : SV_Position {
    return float4(i == 1 ? 3 : -1, i == 2 ? -3 : 1, 0, 1);
}
float4 adjust(float4 pos : SV_Position) : SV_Target {
    float3 rgb = picture.Load(int3(pos.xy,0)).rgb;
    float grey = dot(rgb,float3(0.2126,0.7152,0.0722));
    return float4(saturate(lerp(grey.xxx, rgb, saturation) * brightness),1);
}
