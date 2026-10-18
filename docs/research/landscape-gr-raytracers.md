# Landscape survey: general-relativistic ray tracing software (2026-10-18)

Scope: existing software for tracing light through curved spacetime, with emphasis on real-time / GPU / browser
implementations and warp-drive visualizations. Breadth over depth; each entry is 1-3 lines with a URL.
"Last activity" is given only where a source stated it; GitHub pages fetched without authentication do not expose
commit dates, so many entries say "not visible". Web content was treated as untrusted and is cited, not trusted.

---

## A. Research-grade GR ray tracers

| Project | Language / GPU | Real-time? | Metrics | License | Notes |
|---|---|---|---|---|---|
| **GeoViS** (Müller, Stuttgart -> MPIA) | C++, GSL integrators, MPI; no GPU | No (offline) | Any analytic metric via Motion4D library (dozens incl. Schwarzschild, Kerr, Alcubierre, wormholes) | Not stated on repo page | 4D backward ray tracing; the tool behind all Stuttgart warp images. CPC 2014 (DOI 10.1016/j.cpc.2014.04.013). 27 commits; essentially dormant. https://github.com/tauzero7/GeoViS , https://data.mendeley.com/datasets/y33zc8shj2 |
| **Gyoto** (Obs. Paris) | C++ lib + Python/Yorick; no GPU mentioned | No | Kerr + any analytic plug-in + numerical 3+1 metrics (LORENE-based) | GPL-3.0 | 1,940 commits, v2.0.2 Nov 2025 (MacPorts), polarized RT in 2.0 (arXiv:2311.18802). Only mainstream code that ingests numerical-relativity metrics. https://github.com/gyoto/Gyoto |
| **GRay / GRay2** (Chan, Psaltis, Özel) | GRay: CUDA; GRay2: OpenCL via "lux" framework | No, but very fast (~ns/photon/step) | Kerr (GRay2 uses singularity-free coordinates) | GPL-3.0 | GRay 2013 claimed 50x over "Ray", 1000x over Geokerr. GRay2: ApJ 867 (2018). https://github.com/luxsrc/gray , https://arxiv.org/abs/1303.5057 |
| **ipole** (Mościbrodzka & Gammie) | C; a CUDA port exists (arXiv:2302.02733) | No | Kerr (modified Kerr-Schild), GRMHD dumps (harm3d/iharm3d HDF5) | No LICENSE file (copyright + cite request) | Polarized Stokes IQUV images; EHT workhorse. v2.0 April 2020. https://github.com/moscibrodzka/ipole |
| **RAPTOR** (Bronzwaer et al.) | C + OpenMP; papers claim GPU-capable (hardware-agnostic), repo build is CPU=1 | No | "Any analytic or numerical spacetime"; GRMHD input | GPL-3.0 | RAPTOR I (2018) time-dependent RT, RAPTOR II (2020) polarized. 65 commits. https://github.com/tbronzwaer/raptor , https://ascl.net/1803.015 |
| **BHOSS** (Younsi) + **BHAC** | Fortran/C (not public as far as found) | No | Arbitrary metrics; RKF45 adaptive geodesics; coupled to BHAC GRMHD (AMR) | Not public | Used for EHT theory papers. https://arxiv.org/abs/1907.09196 , BHAC: https://publikationen.ub.uni-frankfurt.de/frontdoor/index/index/docId/47279 |
| **Odyssey** (Pu et al. 2016) | CUDA C/C++ | Odyssey_Edu shows geodesics interactively | Kerr | GPL-3.0 | ">1 ns per photon per RK step" on one GPU. 266 commits. https://github.com/hungyipu/Odyssey , https://arxiv.org/abs/1601.02063 |
| **DNGR** (Double Negative, "Interstellar") | Proprietary C++ (not released) | No (up to 100 h/frame for IMAX) | Kerr | Proprietary (Warner Bros.) | Ray *bundles* (Jacobi/geodesic-deviation) instead of single rays to kill flicker. James, von Tunzelmann, Franklin, Thorne, CQG 2015. https://arxiv.org/abs/1502.03808 |
| **Astray / Astrid** (RWTH Aachen, VMV 2022) | C++ "performance-portable" CPU/GPU, cluster + remote-render UI | Interactive-ish | Any metric tensor; Schwarzschild, Kerr, Kastor-Traschen, Morris-Thorne shown | CC BY paper; code URL not found | https://vr.rwth-aachen.de/publication/02242/ , https://diglib.eg.org/handle/10.2312/vmv20221208 |
| **Gradus.jl** (Baker & Young, Bristol) | Julia; ForwardDiff + DifferentialEquations.jl | No | Spacetime-agnostic (metric components only); Cunningham transfer functions | Open (Codeberg) | MNRAS 2025, arXiv:2510.15049. https://codeberg.org/astro-group/Gradus.jl , https://astro-group.codeberg.page/Gradus.jl/dev |
| **Krang.jl** (D. Chang) | Julia, GPU (CUDA + Apple Metal) + Enzyme autodiff | Fast (analytic) | Kerr only (analytic elliptic-integral geodesics) | MIT | JOSS 2024; last push ~May 2026. https://github.com/dominic-chang/Krang.jl |
| **kgeo** (Chael) / **AART** (Lupsasca et al.) | Python (SciPy elliptic) | No | Kerr analytic (Gralla-Lupsasca) | Open | Reference CPU solvers. https://github.com/achael/kgeo |
| **Einstein Toolkit visualization** | VisIt (HDF5/Carpet), kuibit (Python), ParaView | No | NR data (BSSN), not an optical renderer | GPL/BSD | No lensing ray tracer ships with ET; only a 2021 Oslo MSc thesis bridging ET -> Gyoto via LORENE (interp. error ~1e-5). https://arxiv.org/abs/2104.06376 , https://duo.uio.no/handle/10852/88464 |
| **Magrathea-Pathfinder** | C++11, MPI+threads, hyperoctree AMR | No | Weak-field cosmology only | Open | Adaptive-mesh geodesic integration in N-body light cones. https://github.com/vreverdy/magrathea-pathfinder |

Related: Stuttgart "General-Relativistic Black Hole Visualization" showcase (Müller, Boblest, Weiskopf, EGPGV 2015) https://diglib.eg.org/handle/10.2312/pgv.20151152.029-032

---

## B. Real-time / hobbyist / browser black hole renderers

| Project | Technique | Performance claim | License | URL |
|---|---|---|---|---|
| **oseiskar/black-hole** (WebGL, three.js) | Per-pixel Schwarzschild geodesic ODE in GLSL fragment shader, low step counts; toggles for Doppler, light travel time, disk, planet | 30+ fps @1080p on GTX 750 Ti (Chrome 48) | See COPYRIGHT.md | https://github.com/oseiskar/black-hole , docs: https://oseiskar.github.io/black-hole/docs/physics.html |
| **ebruneton/black_hole_shader** (Bruneton 2020) | **Precomputed tables** (deflection + retarded time) + beam tracing; constant cost per pixel; Gaia sky map; disc shading | "high frame rates" (WebGL2) | BSD-3-Clause | https://github.com/ebruneton/black_hole_shader , demo https://ebruneton.github.io/black_hole_shader/demo/demo.html , paper https://arxiv.org/abs/2010.08735 |
| **rantonels/starless** | CPU numpy, full Schwarzschild geodesics, alpha-blended disk | Not real time | Open | https://github.com/rantonels/starless (forks: raellic adds blackbody+multicore; Haskell port "blackstar") |
| **kavan010/black_hole** | C++17/OpenGL, GLSL compute shader `geodesic.comp`; 2D lensing + 3D; 2.6k stars | GPU "faster"; real-time listed as goal | Not stated | https://github.com/kavan010/black_hole |
| **rossning92/Blackhole** | C++/OpenGL/GLSL real-time, 509 stars, 10 commits | None stated | Not stated | https://github.com/rossning92/Blackhole |
| **RobbyV2/black_hole_wasm_rust** | **WebGPU compute shaders**, Rust->WASM, Schwarzschild u''=-u(1-1.5u^2), leapfrog, 2000 steps/ray, Next.js | None stated | Not stated | https://github.com/RobbyV2/black_hole_wasm_rust |
| **Absulit/points** (WebGPU generative lib) | WGSL raymarched Kerr example (#bh1); author is a WGSL spec editor | Interactive | Open | https://github.com/Absulit/points |
| **Gargantua** (R3F, 2025/26) | Kerr-Schild coordinates, symplectic Euler per pixel, ISCO from BPT formula, Doppler disk | Real time in browser | ? | https://discourse.threejs.org/t/gargantua-a-real-time-kerr-black-hole-ray-tracer-react-three-fiber/92834 |
| **guruprasadregar1-afk/blackhole-physics** (Sep 2026) | WebGL, fixed-step RK4 per pixel; **binary** via heuristic sum of two Schwarzschild deflections; honest writeup of ~10% adjacent-ray outcome flips | Real time | MIT | https://discourse.threejs.org/t/real-time-schwarzschild-binary-black-hole-lensing-in-webgl-with-an-honest-writeup-of-where-the-two-body-integrator-breaks/94150 |
| **Fable grantkot tutorials** | Kerr-Schild per-pixel GPU tracer, validated vs Bardeen critical impact parameters at a=0.95; notes 4-momentum must be flipped for backward tracing because frame dragging is not time-symmetric | Real time | ? | https://fable.grantkot.com/kerr/tutorial.html , https://fable.grantkot.com/blackhole/tutorial.html |
| **coderback/blackhole** | OpenGL compute shaders, Schwarzschild + Kerr | Real time | ? | https://github.com/coderback/blackhole |
| **rmarchet/blackhole-ts** | three.js/GLSL Schwarzschild + approximate frame-dragging | Real time | ? | https://github.com/rmarchet/blackhole-ts |
| **ESA ACT PyHole + WebGL** (Wittig, Grover 2016) | Python+OpenCL tracer produces **precomputed textures**; WebGL page samples them | Real time (lookup) | CC BY IGO | https://www.esa.int/gsp/ACT/phy/Projects/Blackholes/WebGL/ , https://pypi.org/project/grPyHole |
| **SpaceEngine** (Moroz GR tracer) | Two-pass: low-res geodesic tracing then full-res background distortion; Kerr-Newman, Morris-Thorne wormholes, Alcubierre (see C) | Real time, proprietary | Proprietary | https://spaceengine.org/news/blog220812/ |
| **Shadertoy** | Many "black hole" shaders, all per-pixel ray-cast (expensive); none Kerr-rigorous found | Varies | CC BY-NC-SA default | https://www.shadertoy.com/results?query=black+hole |
| **Unity**: ScottyRAnderson/Black-Hole-Simulation (HLSL raymarch, CC BY-NC-SA), HollowaySean/BlackHoleViz_v2; commercial URP/HDRP shaders mostly skybox-warp approximations | Raymarch or texture warp | Real time | Mixed | https://github.com/ScottyRAnderson/Black-Hole-Simulation , https://github.com/HollowaySean/BlackHoleViz_v2 |
| **Unreal**: Ryan James Smith UE5 Niagara lensing (equations from ScienceClic); Fab "Black Hole Volumetric" explicitly non-GR | Raymarch / fake | Real time | Commercial | https://80.lv/articles/a-new-tool-for-creating-black-holes-in-unreal-engine |
| **Vulkan**: Narwhal Engine (Meseguer Orrit, UPF BSc 2023) | Port of a Unity raymarcher to Vulkan; Schwarzschild + Kerr; ">15x faster than original" | Real time | ? | https://repositori.upf.edu/items/0cd5b79f-6ee7-45f9-84d7-60c5025964f3 |
| **VR**: "Black Holes: Light & Matter" (UCD Relativity Group, Quest/SideQuest) lensing level with known foreground-lensing bug; Radboud/Goethe 360deg Sgr A* video | Raymarch / prerendered | Real time / video | Free | https://sidequestvr.com/app/643/black-holes-light-matter |
| **Winterhalter BSc (Stuttgart)** "General-Relativistic Polygon Rendering" | Precomputed lookup texture applied to OpenGL triangle meshes near Schwarzschild BH, with subdivision of distorted triangles | Real time | Thesis | https://elib.uni-stuttgart.de/bitstream/11682/12074/1/BA_FelixWinterhalter.pdf |

---

## C. Warp drive / Alcubierre visualizations

- **Müller & Weiskopf, "Detailed study of null and time-like geodesics in the Alcubierre Warp spacetime"** (GRG 2012, arXiv:1107.5650). Non-affinely parametrized geodesic equation (standard parametrization is numerically unstable for the time-dependent metric); Jacobi equation + Sachs bases for lensing; dragging/geodesic precession. Images rendered offline with **GeoViS**. https://arxiv.org/abs/1107.5650
- **Stuttgart WARP project page**: "View from the bridge" at v=0.01c, c, 2c (plain + grid), outside approach/passing panoramas, distant-observer movies, particle movies, interactive WebGL expansion view; **JRelStarFlight** Java/GLSL app (inside-bubble stellar-sky view, point-like stars, compares with SR observer) with Linux/Windows downloads + technote. https://www.vis.uni-stuttgart.de/en/research/research-topics/scientific_visualization/relativistic-visualization/warp/ , technote https://www.vis.uni-stuttgart.de/documentcenter/Projekte-Zusatzmaterialien/WARP/technote.pdf
- **Weiskopf dissertation (Tübingen 2001)**, Sec. 9.4: 4D nonlinear ray tracing of a warp ship passing Earth/Mars/Jupiter/Saturn at 0.8c, 1.5c, 2.5c (video). https://publikationen.uni-tuebingen.de/xmlui/bitstream/handle/10900/48159/pdf/09warp.html
- **Clark, Hiscock, Larson 1999**: null geodesics from inside the bubble; apparent horizon behind the bubble (theory basis, no renderer).
- **Warp Factory** (Applied Physics / UAH; Helmerich, Fuchs et al. 2024; arXiv:2404.10855 and CQG "Analyzing Warp Drive Spacetimes with Warp Factory" arXiv:2404.03095). MATLAB, MIT, 355 stars; 3D finite-difference stress-energy solver, energy conditions, shear/expansion/vorticity scalars, momentum-flow plots, GPU acceleration. **No ray tracing / optics / geodesics**: it renders tensors, not light. https://github.com/NerdsWithAttitudes/WarpFactory , https://mathworks.com/matlabcentral/fileexchange/163836-warpfactory
- **SpaceEngine (2022 blog)**: real-time Alcubierre bubble in shader (two-pass geodesic trace), ship composited via screen-space image+depth; **only sub-luminal bubbles rendered physically** ("always renders the bubble as though it is STL"); cockpit FTL view "planned". Proprietary. https://spaceengine.org/news/blog220812/
- **ScienceClic, "Alcubierre's Warp Drive | What would it look like?"** (Alessandro Roussel, YouTube, 1 Sep 2026; 898K views by 18 Oct 2026). Offline ray tracing of a time-dependent Alcubierre bubble carrying an extended ship that accelerates past c, cruises and stops: seen from behind (the ship fades into the bubble), from the front (the ship appears at its destination first, then vanishes from its start), from the side (the superluminal "sonic boom": one image pair appears and splits, one bubble advancing, one receding), and from the cockpit at 6c (forward sky compressed and about 3x brighter, rear sky dark and distorted; after arrival the bubble's image retreats to the start). The closest public match to warp-sim's warp scenes found so far. The same in-house tracer made his Schwarzschild 360° infall (volumetric Keplerian disc, parallel-transported camera), the Interstellar wormhole and Kerr-with-disc reproductions, and an Oppenheimer-Snyder collapse ("Visualizing the birth of a Black Hole", Feb 2026). Closed source: his LinkedIn describes a C++ lensing algorithm for static and rotating black holes, built since 2016 as an After Effects plugin meant for sale; no public repository found. Pre-rendered video only, all rights reserved. https://www.youtube.com/watch?v=JCAVh1wpBMU , https://www.youtube.com/watch?v=oRSmMDH11Ss , https://www.youtube.com/watch?v=ABFGKdKKKyg , https://www.youtube.com/watch?v=eWjLSlrcIDE
- **Rodal, arXiv:2512.20738 (Dec 2025)**: plots of curvature invariants (I, R, r1, r2, Kretschmann) of the Alcubierre metric; no optics. https://arxiv.org/abs/2512.20738
- **HermiTech-LLC/WB-Viz**: static Python plots of the Alcubierre shape function; not a ray tracer. https://github.com/HermiTech-LLC/WB-Viz
- **Astray** figure list includes Kastor-Traschen and Morris-Thorne but Alcubierre was not confirmed.
- **Not found**: any open-source Alcubierre ray tracer on GitHub; any interactive (GPU, real-time) FTL inside-the-bubble view other than the 2011 JRelStarFlight Java app (stars only, no extended objects); any Shadertoy/WebGL/WebGPU warp-bubble shader; any ray-traced visualization of the newer "physical" warp metrics (Bobrick-Martire, Lentz, Fuchs "constant-velocity subluminal").

---

## D. Adaptive / hierarchical acceleration structures and analytic shortcuts

Precomputation / lookup:
- **Bruneton 2020** (arXiv:2010.08735): two small 2D tables (deflection, retarded time) for Schwarzschild; beam tracing with texture filtering for stars; constant per-pixel cost. Only exact for the static spherically symmetric case. https://arxiv.org/abs/2010.08735
- **ESA PyHole** textures (2016): offline OpenCL trace -> texture sampled in WebGL. https://www.esa.int/gsp/ACT/phy/Projects/Blackholes/WebGL/
- **Winterhalter (Stuttgart BSc)**: lookup texture for polygon (mesh) rendering near Schwarzschild. https://elib.uni-stuttgart.de/bitstream/11682/12074/1/BA_FelixWinterhalter.pdf
- **Kerr 2D-parameter trick**: several hobby renderers reduce Schwarzschild to the (b, r) plane and integrate u''=-u(1-1.5u^2) (RobbyV2, threejs posts).

Neural:
- **GravLensX, "Learning Null Geodesics for Gravitational Lensing Rendering in GR"** (arXiv:2507.15775, 2025): one 12-layer residual MLP per BH (near field) + one far-field MLP, inputs (x0, dir, lambda) -> position; physics-informed velocity loss; 2- and 3-BH **superposed Kerr** systems; 13.8 GPU-h per near-field net + 33.5 GPU-h far-field (RTX 3090); 15x (disk+sky) / 26x (sky only) faster than Euler ground truth. No code link; project page myuansun.github.io/gravlensx. https://arxiv.org/html/2507.15775v1

Adaptive mesh / octree:
- **Magrathea-Pathfinder** (arXiv:2111.08744): hyperoctree AMR with bit-indexed cells, adaptive-step geodesics -- but weak-field cosmology only. https://arxiv.org/abs/2111.08744
- **Moreno Triana thesis (SISSA)**: null geodesics on AMReX AMR with GPU for GRMHD post-processing. https://iris.sissa.it/retrieve/6b30d684-f549-4e01-a522-ab17a4496324/thesis_MorenoTriana.pdf
- **Tree-based AMR volume ray tracing** (Wang et al. CGF 2020) and **"Tracing Analytic Ray Curves ... in Non-linear Media"** (arXiv:1409.2235) are the graphics-side analogues (curved rays through adaptive meshes), not GR. https://arxiv.org/abs/1409.2235
- **"Real-Time Visualization in Non-Isotropic Geometries"** (arXiv:2002.09533): real-time geodesic rendering of Finsler/non-isotropic geometries; abstract does not claim GR. https://arxiv.org/abs/2002.09533
- **BHAC/BHOSS, Gyoto** interpolate *numerical* AMR/spectral metric data but use it as input, not as an acceleration structure for rays.
- **DNGR ray bundles** (A) and Müller-Weiskopf Jacobi/Sachs (C) are the "transfer-map-per-beam" idea applied at beam granularity, not per cell.
- **Not found**: any paper/project that stores a *precomputed per-cell ray transfer map* (entry state -> exit state) in an octree / sparse voxel grid for strong-field or time-dependent spacetimes; any "light field" / plenoptic representation of a curved spacetime; any use of hardware RT cores (BVH) for geodesic rendering.

Kerr analytic shortcuts (relevant only if you want a Kerr fast path):
- Carter constant + Mino time -> elliptic integrals: Dexter & Agol 2009 (Fortran "geokerr"), Gralla & Lupsasca 2019 formalism -> **kgeo**, **AART**, **Krang.jl** (GPU, Metal-capable), JacobiElliptic.jl, ynogkm (Kerr-Newman). https://arxiv.org/abs/0903.0620 , https://github.com/achael/kgeo , https://github.com/dominic-chang/Krang.jl
- Cunningham/Bardeen transfer functions: Gradus.jl computes them via autodiff root-finding. https://arxiv.org/abs/2510.15049
- Kerr-Schild (Cartesian, horizon-penetrating) coordinates are what every real-time Kerr shader uses to avoid pole/horizon trouble (Gargantua, grantkot, GRay2's "special coordinates").

---

## E. Numerical-relativity data for BBH mergers a renderer could consume

- **SXS catalog** (3rd catalog 2025, arXiv:2505.13378; 3,756 BBH configurations). Public data = **waveforms** (rhOverM, rMPsi4 HDF5; new compressed format) + **Horizons.h5** (apparent-horizon time series: centroids, areal masses, spins). Access via `pip install sxs` / data.black-holes.org. **The 4-metric on the grid is NOT published**; SpEC itself is not public. So an SXS-driven renderer can only reconstruct an *approximate* metric (e.g., superposed boosted Kerr-Schild from the horizon trajectories) or use waveform-informed analytic models. https://arxiv.org/abs/1904.04831 , https://pypi.org/project/sxs/ , https://scri.readthedocs.io/
- **Bohn et al. 2015, "What does a binary black hole merger look like?"** (CQG 32, 065002; arXiv:1410.7775). Method: 3+1 split (alpha, beta^i, gamma_ij) from SpEC; integrate backward null geodesics with normalized momentum Pi_i = p_i/(alpha p^0) plus ln(alpha p^0) to flag horizon capture; stop at large R where metric treated flat; 4x4 subpixel sampling. Code not released. Two SXS movies (face-on, edge-on): https://www.youtube.com/watch?v=vNnBnRuzHJ0 , https://www.youtube.com/watch?v=-Kgfxl1Jk6k ; news post https://www.black-holes.org/2014/10/28/New-Movies
- **SXS Lensing team** 2016 APS poster: SpEC + raytracing lensing code (internal). https://meetings-archive.aps.org/apr/2016/l1/26
- **NASA Goddard (Schnittman & Powell 2021)**: binary with two accretion disks, offline ray tracing on Discover (2% of 129k cores for ~1 day; "a decade on a desktop"). Internal code. https://www.nasa.gov/universe/new-nasa-visualization-probes-the-light-bending-dance-of-binary-black-holes/
- **Einstein Toolkit** (open; BSSN, Carpet/CarpetX AMR, HDF5/OpenPMD output): you *can* dump lapse/shift/3-metric on the AMR grid and ray-trace through it. Tools: kuibit (Python reader), VisIt, Oslo MSc ET->Gyoto bridge via LORENE (not on GitHub). GW150914/GW170814 example sims exist. https://arxiv.org/abs/2104.06376 , https://ekohaes8.ncsa.illinois.edu/~rhaas/etwebsite/visualize.html
- **GRChombo** (open, AMR, Chombo) similarly evolves BBH; no lensing viz found. https://ascl.net/2306.039
- **Bothros** (RIT CCRG): post-processing radiative imaging for single/binary BH MHD sims. https://ccrg.rit.edu/index.php/content/software/bothros
- **GravLensX** (D) shows that "superposed Kerr" is the de-facto analytic stand-in for binaries in rendering work; the Sep-2026 threejs binary demo uses an even cruder additive-deflection heuristic.

---

## F. Platform options for a GPU ray tracer in 2026

Browser (WebGPU):
- **Shipping status** (gpuweb implementation-status wiki): Chrome/Edge Dawn: Mac/Win/ChromeOS since 113, Android since 121 (ARM/Qualcomm/Intel; Imagination 139), Linux Intel Gen12+ 144, NVIDIA/Wayland 147, else flags. **Safari 26** default on macOS/iOS/iPadOS/visionOS. **Firefox** (wgpu): Windows 141, Apple-Silicon macOS 145 (26+) / 147 (all macOS); Linux + Android "expected 2026" (still Nightly/flag). https://github.com/gpuweb/gpuweb/wiki/implementation-status
- **Spec**: W3C Candidate Recommendation Drafts throughout 2026 (latest seen 2026-06-15). https://www.w3.org/TR/2026/CRD-webgpu-20260615/
- **Compute shaders** are core WebGPU (storage buffers, workgroups, atomics). **No f64 in WGSL** (only f32, f16 via extension, AbstractFloat at compile time); 2022 W3C thread: "no concrete plans". Double-single emulation (luma.gl fp64 module style) is the workaround if geodesic integration near horizons needs it. https://lists.w3.org/Archives/Public/public-gpu/2022Apr/0005.html , https://luma.gl/next/docs/api-reference/shadertools/shader-modules/fp64-arithmetic
- **Existing GR work in WebGPU**: RobbyV2/black_hole_wasm_rust (Rust+WASM compute, Schwarzschild), Absulit/points Kerr raymarch example, a Hugging Face Space Schwarzschild demo, a Kerr WebGPU/TypeScript hobby project (no repo found). Nothing research-grade, nothing time-dependent, nothing warp. https://github.com/RobbyV2/black_hole_wasm_rust , https://github.com/Absulit/points

Native:
- **wgpu (Rust)**: v30.0.1 (22 Aug 2026), v29.x Jul 2026, v28 Dec 2025; same code targets Vulkan/Metal/DX12/GL and WebGPU via WASM; is Firefox's implementation; wgpu-native exposes a C API (last push May 2026). Best single-codebase path for "browser + desktop". https://github.com/gfx-rs/wgpu/releases , https://github.com/gfx-rs/wgpu-native
- **Dawn (C++)**: Chrome's implementation; usable natively (Node.js WebGPU module, dawn-sys crate 1.0.3 Jun 2025). https://developer.chrome.com/docs/web-platform/webgpu/webgpu-ecosystem
- **Vulkan compute** (f64 available on desktop GPUs via shaderFloat64; UPF Narwhal engine precedent), **Metal** (Krang.jl runs on Apple M-series; no f64), **CUDA/OpenCL** (GRay/GRay2/Odyssey precedent, f64 available). GPU f64 throughput is 1/32 to 1/64 of f32 on consumer NVIDIA, so f32 + careful coordinates (Kerr-Schild, non-affine parametrization per Müller-Weiskopf) is the realistic design for real time.
- **Hardware ray tracing (RT cores / Vulkan RT / Metal RT)** is useless for curved rays directly, but could accelerate the *scene intersection* step of a piecewise-linear geodesic (short straight segments per cell). No project found doing this.

---

## What nobody seems to have built yet (based on this survey)

1. An **open-source, real-time, GPU (WebGPU/wgpu) Alcubierre/warp renderer** with extended scene objects and both inside-bubble (incl. FTL) and outside views. Stuttgart's 2011 Java app shows stars only; ScienceClic (2026) ray-traces a time-dependent FTL bubble with a ship, inside and out, but as closed-source pre-rendered video; SpaceEngine is proprietary and refuses FTL; Warp Factory renders tensors, not light.
2. A **hierarchical / octree precomputed ray-transfer structure** for strong-field or time-dependent spacetimes (per-cell entry->exit map, refined where curvature is high). Lookup-table approaches exist only for static Schwarzschild (Bruneton, ESA); AMR geodesics exist only for weak-field cosmology (Magrathea) or as metric *input* (BHAC/Gyoto).
3. **Ray tracing through time-dependent numerical-relativity metrics in the browser**, or indeed any public code that ingests Einstein Toolkit / SXS-derived data for optical rendering (Bohn's SpEC code, SXS Lensing, NASA Goddard are all internal; the only open bridge is an unpublished Oslo MSc ET->Gyoto converter).
4. A renderer that handles **binary mergers with a physically motivated interpolating metric** rather than naive superposed Kerr / additive deflection (GravLensX and the 2026 threejs demo both superpose).
5. **Beam/bundle tracing (DNGR-style geodesic deviation) in real time** -- only DNGR (offline, proprietary) and Bruneton (static Schwarzschild tables) do beams; all real-time hobby renderers trace single rays and suffer aliasing/flicker near the photon ring.
6. Any serious treatment of **f32 precision limits for GPU geodesic integration** in WGSL (no f64), e.g. double-single emulation or compensated integrators for near-horizon / long-path rays.
