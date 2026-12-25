use super::*;

// Always use the same RGB operation on both hardware and software decoded
// frames. Vendor video-processor filters may differ in range or availability.
pub(super) struct Filter {
    pub source: ID3D11Texture2D,
    view: ID3D11ShaderResourceView,
    target: ID3D11RenderTargetView,
    vs: ID3D11VertexShader,
    ps: ID3D11PixelShader,
    constants: ID3D11Buffer,
    viewport: D3D11_VIEWPORT,
}
impl Filter {
    pub fn new(dev: &ID3D11Device, chain: &IDXGISwapChain, size: (u32, u32)) -> Result<Self> {
        unsafe {
            let format = DXGI_FORMAT_B8G8R8A8_UNORM;
            let required = (D3D11_FORMAT_SUPPORT_SHADER_LOAD.0
                | D3D11_FORMAT_SUPPORT_RENDER_TARGET.0
                | D3D11_FORMAT_SUPPORT_TEXTURE2D.0) as u32;
            ensure!(
                dev.CheckFormatSupport(format)? & required == required,
                "BGRA video processing unavailable"
            );
            let desc = D3D11_TEXTURE2D_DESC {
                Width: size.0,
                Height: size.1,
                MipLevels: 1,
                ArraySize: 1,
                Format: format,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                BindFlags: (D3D11_BIND_SHADER_RESOURCE | D3D11_BIND_RENDER_TARGET).0 as u32,
                ..Default::default()
            };
            let (mut src, mut srv, mut vs, mut ps, mut cb) = (None, None, None, None, None);
            dev.CreateTexture2D(&desc, None, Some(&mut src))?;
            let source = src.context("Video filter texture")?;
            dev.CreateShaderResourceView(&source, None, Some(&mut srv))?;
            dev.CreateVertexShader(
                include_bytes!(concat!(env!("OUT_DIR"), "/vertex.bin")),
                None,
                Some(&mut vs),
            )?;
            dev.CreatePixelShader(
                include_bytes!(concat!(env!("OUT_DIR"), "/adjust.bin")),
                None,
                Some(&mut ps),
            )?;
            dev.CreateBuffer(
                &D3D11_BUFFER_DESC {
                    ByteWidth: 16,
                    BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                    ..Default::default()
                },
                None,
                Some(&mut cb),
            )?;
            let mut target = None;
            let back: ID3D11Texture2D = chain.GetBuffer(0)?;
            dev.CreateRenderTargetView(&back, None, Some(&mut target))?;
            Ok(Self {
                target: target.context("Filter output view")?,
                source,
                view: srv.context("Video source view")?,
                vs: vs.context("Video vertex shader")?,
                ps: ps.context("Video pixel shader")?,
                constants: cb.context("Video controls")?,
                viewport: D3D11_VIEWPORT {
                    Width: size.0 as f32,
                    Height: size.1 as f32,
                    MaxDepth: 1.,
                    ..Default::default()
                },
            })
        }
    }
    pub fn update(&self, context: &ID3D11DeviceContext, levels: [f32; 2]) {
        let values = [levels[0], levels[1], 0., 0.];
        unsafe {
            context.UpdateSubresource(&self.constants, 0, None, values.as_ptr().cast(), 0, 0);
        }
    }
    pub fn draw(&self, ctx: &ID3D11DeviceContext) {
        unsafe {
            ctx.OMSetRenderTargets(Some(&[Some(self.target.clone())]), None);
            ctx.RSSetViewports(Some(&[self.viewport]));
            ctx.IASetInputLayout(None);
            ctx.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            ctx.VSSetShader(&self.vs, None);
            ctx.PSSetShader(&self.ps, None);
            ctx.PSSetConstantBuffers(0, Some(&[Some(self.constants.clone())]));
            ctx.PSSetShaderResources(0, Some(&[Some(self.view.clone())]));
            ctx.Draw(3, 0);
            ctx.PSSetShaderResources(0, Some(&[None]));
            ctx.PSSetConstantBuffers(0, Some(&[None]));
            ctx.OMSetRenderTargets(None, None);
        }
    }
}
