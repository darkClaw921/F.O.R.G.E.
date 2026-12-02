# sites-motion-demo.createShader

Creates and compiles a native WebGL shader from an inlined trusted GLSL string, checks COMPILE_STATUS, returns the shader or throws the compiler info log after deletion. The program initializer also checks LINK_STATUS and enters visible compatibility mode on failure. No shader source is fetched externally; detailed failure text goes to console and data-render-error rather than product-facing stack traces.
