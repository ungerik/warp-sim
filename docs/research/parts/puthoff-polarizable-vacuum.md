# Puthoff's polarizable-vacuum (PV) representation of GR: papers, metric, tests, critiques, and what it takes to render PV spacetimes in warp-sim

Conventions in these notes: Puthoff writes signature (+,−,−,−) with c and G kept; formulas meant for the warp-sim metric compiler are restated in G = c = M = 1, signature (−,+,+,+), Cartesian isotropic coordinates. Items tagged **[DERIVED]** are my own derivations (checked symbolically with SymPy 1.14 or numerically with mpmath in a scratch environment outside the repo), not published results. Search coverage: arXiv API (author and title/abstract queries), INSPIRE-HEP (Puthoff author record; the 39 records citing gr-qc/9909037; the 80 records citing Boonserm et al. 2018), and web search. ADS and Google Scholar were not queried directly.

## Q1. Which PV papers exist (Puthoff and co-authors, antecedents, later authors)?

### Takeaway
The Puthoff PV corpus is small: one foundational paper (arXiv 1999, Found. Phys. 2002, plus a Kluwer proceedings version), one JBIS 2002 propulsion overview with a short "metric engineering" appendix (Ibison later withdrew from the arXiv version), and one 2004/2005 Levi-Civita-effect note with Maccone and Davis. The real follow-up physics, including the decisive binary-pulsar critique, came from Puthoff's own Austin colleague Michael Ibison. The exponential metric that PV produces also has a separate 60-year literature (Papapetrou, Yilmaz, Ni, Rosen, Watt & Misner, Boonserm–Visser, Makukov–Mychelkin) that carries most of the strong-field results.

### Cited Findings
**Puthoff's PV papers (sole or co-authored)**
- H. E. Puthoff, "Polarizable-Vacuum (PV) representation of general relativity", arXiv gr-qc/9909037. v1 posted 1999-09-10; v2 2001-02-19 ("corrected missing minus signs in eqns 68 and 71"). Published as "Polarizable-Vacuum (PV) Approach to General Relativity", Found. Phys. 32(6), 927–943 (2002), doi:10.1023/A:1016011413407 — [arXiv](https://arxiv.org/abs/gr-qc/9909037); [Wikipedia reference list](https://en.wikipedia.org/wiki/Polarizable_vacuum)
- A proceedings version: Puthoff, "Polarizable-vacuum approach to general relativity", in *Gravitation and Cosmology: From the Hubble Radius to the Planck Scale*, eds. Amoroso, Hunter, Kafatos, Vigier (Kluwer, Dordrecht, 2002), pp. 431–446 — [cited as ref. 1 in Puthoff, Maccone & Davis](https://arxiv.org/abs/physics/0403064); [cited as "in press, 2001" in the JBIS paper](https://arxiv.org/abs/astro-ph/0107316v1)
- H. E. Puthoff, S. R. Little, M. Ibison, "Engineering the Zero-Point Field and Polarizable Vacuum For Interstellar Flight", presented at the First International Workshop in Field Propulsion, University of Sussex, January 2001; arXiv astro-ph/0107316 v1 (2001-07-17) — [arXiv v1](https://arxiv.org/abs/astro-ph/0107316v1)
- The arXiv entry astro-ph/0107316 was withdrawn in v3 (2010-10-26) with the comment "Paper withdrawn. Author Ibison does not subscribe to some of the speculations in this document." — [arXiv](https://arxiv.org/abs/astro-ph/0107316)
- It was re-posted as arXiv 1012.5264 (2010-12-23) with authors H. E. Puthoff and S. R. Little only, journal ref. J. Br. Interplanet. Soc. 55, 137–144 (2002) — [arXiv](https://arxiv.org/abs/1012.5264); INSPIRE also lists the JBIS publication under Puthoff & Little — [INSPIRE Puthoff record list](https://inspirehep.net/literature?q=a%20H.E.Puthoff.1)
- PV content of the JBIS paper is limited to Section 4 ("The space-time metric ('metric engineering' approach)"), Tables 1–2 and Appendix B ("Metric engineering solutions", Eqs. B1–B6); the rest is about ZPE and hidden momentum (out of scope here) — [arXiv v1](https://arxiv.org/abs/astro-ph/0107316v1)
- H. E. Puthoff, C. Maccone, E. W. Davis, "Levi-Civita Effect in the polarizable vacuum (PV) representation of general relativity", arXiv physics/0403064 (2004-03-10) — [arXiv](https://arxiv.org/abs/physics/0403064); cited as "H. E. Puthoff, E. W. Davis, and C. Maccone, Gen. Rel. Grav. 37, 483 (2005)" — [Ye 2009, ref. 11](https://arxiv.org/abs/0903.3665)
- H. E. Puthoff, "Linearized Turbulent Fluid Flow as an Analog Model for Linearized General Relativity (Gravitoelectromagnetism)", sole author. The correct ID is **arXiv 0808.3404** (2008-08-25; v3 "Eqns. (41) corrected"). The ID 0808.3401 given in the brief is a different paper (Dolag et al., "Substructures in hydrodynamical cluster simulations") — [0808.3404](https://arxiv.org/abs/0808.3404); [0808.3401](https://arxiv.org/abs/0808.3401)
- The turbulent-flow paper is a gravitoelectromagnetism analog (truncated Reynolds system ↔ Maxwell-like GEM equations). Its text never uses "polarizable" or PV; it only gestures at "an underlying vacuum structure such as a quantum liquid" — [arXiv 0808.3404](https://arxiv.org/abs/0808.3404)
- Adjacent co-authored work that is not PV: Ibison, Puthoff & Little, "The speed of gravity revisited", arXiv physics/9910050 (1999), a rebuttal of Van Flandern within standard EM and GR — [arXiv](https://arxiv.org/abs/physics/9910050)
- Cross-references only (out of scope): Puthoff, "SETI, the velocity-of-light limitation, and the Alcubierre warp drive", Phys. Essays 9, 156 (1996), cited by PV ref. 21 as the "metric engineering" origin — [gr-qc/9909037](https://arxiv.org/abs/gr-qc/9909037); Puthoff, "Advanced Space Propulsion Based on Vacuum (Spacetime Metric) Engineering", JBIS 63, 82–89 (2010), arXiv 1204.2184; E. W. Davis, "General relativistic faster-than-light propulsion for interstellar flight" (2024), which cites PV — [INSPIRE citing list](https://inspirehep.net/literature?q=refersto%3Arecid%3A507051)
- INSPIRE shows 39 citing records for gr-qc/9909037 (as of 2026-10-18), mostly non-mainstream (Fiscaletti, Consoli, Unzicker, Carroll, Edwards, Sarazin et al.). The 2023 PRL by Tkatchenko & Fedorov is one exception — [INSPIRE](https://inspirehep.net/literature?q=refersto%3Arecid%3A507051)

**Antecedents cited by Puthoff and Ibison**
- H. A. Wilson, "An electromagnetic theory of gravitation", Phys. Rev. 17, 54–59 (1921); R. H. Dicke, "Gravitation without a principle of equivalence", Rev. Mod. Phys. 29, 363–376 (1957); R. H. Dicke, "Mach's principle and equivalence", Varenna Course XX (1961), pp. 1–49 — [PV refs. 2–3](https://arxiv.org/abs/gr-qc/9909037)
- Puthoff takes the K-field Lagrangian constants λ = c⁴/32πG and f(K) = 1/K² from Dicke's 1961 Varenna lectures ("As indicated by Dicke in the second citation of Ref. 3") — [PV text before Eq. 55](https://arxiv.org/abs/gr-qc/9909037)
- Optical-medium analogy: Volkov, Izmest'ev & Skrotskii, Sov. Phys. JETP 32, 686 (1971); F. de Felice, Gen. Rel. Grav. 2, 347 (1971). THεµ framework: Lightman & Lee, PRD 8, 364 (1973); Will, PRD 10, 2330 (1974); Haugan & Will, PRD 15, 2711 (1977). Atkinson, "General relativity in Euclidean terms", Proc. Roy. Soc. 272, 60 (1962) — [PV refs. 4–7, 23](https://arxiv.org/abs/gr-qc/9909037)
- Ibison: Wilson (1921) was "probably the first to suggest extension of the (specifically) refractive index paradigm to include matter". Atkinson (1962, 1965) gave the K-dependence of rest mass needed for matter to follow Schwarzschild geodesics. Dicke (1957) outlined the theory "prior to the later development of the Brans-Dicke theory" — [Ibison, astro-ph/0302273v3](https://arxiv.org/abs/astro-ph/0302273)

**Later PV-labelled work by others**
- M. Ibison, "Investigation of the polarizable vacuum cosmology", arXiv astro-ph/0302273. v3 (2004-02-03) adds the binary-pulsar radiation calculation ("Submitted to ApJ"; I found no journal record) — [arXiv](https://arxiv.org/abs/astro-ph/0302273)
- M. Ibison, "Cosmological test of the Yilmaz theory of gravity", Class. Quant. Grav. 23, 577–589 (2006), arXiv 0705.0080 — [arXiv](https://arxiv.org/abs/0705.0080)
- X.-H. Ye & Q. Lin, "Gravitational lensing analyzed by graded refractive index of vacuum", J. Opt. A 10, 075001 (2008), arXiv 0711.0633; Ye & Lin, "Inhomogeneous vacuum: an alternative interpretation of curved spacetime", Chin. Phys. Lett. 25, 1571 (2008); Ye, "Polarizable vacuum analysis of the gravitational metric tensor", arXiv 0903.3665; Ye, "Polarizable vacuum analysis of electric and magnetic fields", arXiv 0902.1305 — [0711.0633](https://arxiv.org/abs/0711.0633); [0903.3665](https://arxiv.org/abs/0903.3665); [INSPIRE](https://inspirehep.net/literature?q=refersto%3Arecid%3A507051)
- J. Broekaert, "A spatially-VSL gravity model with 1-PN limit of GRT", Found. Phys. 38, 409–435 (2008), arXiv gr-qc/0405015. It adds a "sweep velocity" field w for moving sources to reach full 1PN agreement — [arXiv](https://arxiv.org/abs/gr-qc/0405015)
- J. T. Desiato & C. R. Storti (2003), "The Electromagnetic Zero-Point Field and the Flat Polarizable Vacuum Representation": found only as a library catalogue record — [catalogue](https://ebusca.uv.mx/Record/cern-793193)
- Other PV-citing items: Consoli & Costanzo (gr-qc/0604009, 0710.5613), Edwards (Astrophys. Space Sci. 351, 401, 2014), Sarazin et al. (EPJC 78, 444, 2018), and S. L. Robertson, "Newtonian gravity predictions for Gravity Probe B" (gr-qc/0502088), which predicts a gravitomagnetic precession "one fourth as large as predicted by General Relativity" — [INSPIRE](https://inspirehep.net/literature?q=refersto%3Arecid%3A507051); [Robertson](https://arxiv.org/abs/gr-qc/0502088)

**The exponential-metric literature (same static metric, different theories)**
- Boonserm et al. trace the exponential metric through ref. [1–19]: Yilmaz (Phys. Rev. 111, 1417, 1958; PRL 27, 1399, 1971; Ann. Phys. 81, 179, 1973), Clapp (PRD 7, 345, 1973), Rastall (1975), Robertson (ApJ 515, 365, 1999), Ibison (2006), Ben-Amots (2007, 2011), Svidzinsky (2009, 2017), Martinis & Perkovic (2010) — [Boonserm et al. 2018](https://arxiv.org/abs/1805.03781)
- Makukov & Mychelkin: the solution was "first found by Papapetrou [Z. Phys. 139, 518 (1954)] and rediscovered later by Yilmaz" — [PRD 98, 064050 (2018)](https://arxiv.org/abs/1809.05290)
- Ernazarov calls it the "Yılmaz-Rosen metric" — [arXiv 2510.21625](https://arxiv.org/abs/2510.21625)
- Watt & Misner, "Relativistic Scalar Gravity: A Laboratory for Numerical Relativity", arXiv gr-qc/9910032 (1999). This stratified conformally flat scalar theory has exactly the PV metric (their Eq. 2.23) — [arXiv](https://arxiv.org/abs/gr-qc/9910032)
- 2023–2026 exponential-metric papers citing Boonserm et al.:
  - Manna, Rahaman & Chowdhury, "Strong lensing in the exponential wormhole spacetimes", New Astron. 102, 102040 (2023)
  - Mazharimousavi, "Axially symmetric exponential metric", Phys. Dark Univ. 43, 101412 (2024)
  - Mazharimousavi, "Charged axially symmetric exponential metric", PLB 873, 140186 (2026)
  - Mychelkin, Suliyeva & Makukov, IJMPD 35, 2550085 (2026)
  - Saeed & Iftikhar, EPJ Plus 141, 591 (2026)
  - Ernazarov, arXiv 2511.13471 and 2607.08880
  - [INSPIRE citing list](https://inspirehep.net/literature?q=refersto%3Arecid%3A1672495)

### Inferences
- The only PV papers Puthoff wrote himself are the 1999/2002 tutorial, its Kluwer twin, the JBIS appendix and the Levi-Civita note. None goes beyond static, diagonal, spherically or planar-symmetric solutions. The "metric engineering" content is Tables 1–2 plus the over-charged trigonometric solution in JBIS Appendix B.
- Ibison's 2010 withdrawal from the arXiv JBIS preprint, and his 2004 result that PV fails the binary pulsar (Q5), were written from inside Puthoff's own institute. That makes them the most direct PV-specific critique on record.

### Gaps
- I could not confirm the printed author list of JBIS 55, 137 (2002). arXiv v1 lists Puthoff, Little, Ibison; the 2010 re-post and INSPIRE list Puthoff and Little.
- I could not find the Depp STAIF paper on PV and Reissner–Nordström. The Desiato & Storti PV papers appear only as a catalogue record; their content is unverified.
- ADS and Google Scholar were not queried, so PV citations in non-INSPIRE engineering venues (AIAA, STAIF/AIP Conf. Proc., Physics Essays) may be missing.

## Q2. Line element, field equations, relation to Yilmaz/Ni/Rosen, PPN and the classical tests

### Takeaway
PV is a single scalar K on a flat background. Matter and light couple to the metric ds² = c²dt²/K − K(dx² + dy² + dz²). The static vacuum field equation reduces to ∇² ln K = 0, giving K = exp(2GM/rc²): the Papapetrou/Yilmaz exponential metric. That metric matches Schwarzschild through first post-Newtonian (1PN) order (β = γ = 1), so redshift, 1PN light bending, perihelion advance and Shapiro delay all agree with GR. As a theory, though, PV is a stratified, preferred-frame scalar theory structurally identical to Ni's Lagrangian-based stratified theory. Its PPN set includes α1 = −8 and zero gravitomagnetism.

### Cited Findings
- **Constitutive postulate.** D = εE = Kε₀E (Eq. 3). Keeping the fine-structure constant fixed forces ε → Kε₀ and µ → Kµ₀ (Eq. 6), so c → c/K (Eq. 7) — [Puthoff, gr-qc/9909037](https://arxiv.org/abs/gr-qc/9909037)
- **Rod, clock and mass scalings** (Table; Eqs. 8–13): E = E₀/√K, m = m₀K^{3/2} (Eq. 9), ω = ω₀/√K (Eq. 10), Δt = Δt₀√K (Eq. 11), Δr = Δr₀/√K (Eq. 13). Locally measured light speed renormalises to c (Eq. 15) — [Puthoff](https://arxiv.org/abs/gr-qc/9909037)
- **Line element** (Eqs. 17–19): ds² = (1/K)c²dt² − K(dx² + dy² + dz²), g₀₀ = 1/K, g₁₁ = g₂₂ = g₃₃ = −K. Puthoff calls it "an isotropic coordinate system, familiar in GR studies" — [Puthoff](https://arxiv.org/abs/gr-qc/9909037)
- **Static spherical solution** (Eqs. 20, 44, 62): K = e^{2GM/rc²}, i.e. ds² = e^{−2GM/rc²}c²dt² − e^{2GM/rc²}(dr² + r²dΩ²) — [Puthoff](https://arxiv.org/abs/gr-qc/9909037)
- **Lagrangian.**
  - K-field term (Eq. 55): L_K = −(λ/K²)[(∇K)² − (1/(c/K)²)(∂K/∂t)²], with λ = c⁴/32πG, f(K) = 1/K².
  - Particle term (Eq. 49): L_p = −(m₀c²/√K)√(1 − (v/(c/K))²).
  - EM term (Eq. 53): −½(B²/(Kµ₀) − Kε₀E²).
  - Total density: Eq. 56.
  - [Puthoff](https://arxiv.org/abs/gr-qc/9909037)
- **Equations of motion.** The particle equation (Eqs. 57–58) is the Lorentz force plus a "dielectric force" ∝ ∇K. As m₀ → 0 and v → c/K, a photon is deflected twice as much as a slow particle. The K field equation (Eq. 59; restated cleanly as Eq. A-3 in the Levi-Civita note) is a wave equation for √K with propagation speed c/K. It is sourced by mass density, EM energy density, and K-field energy density, and the EM and K-field energies enter "with opposite signs" — [Puthoff](https://arxiv.org/abs/gr-qc/9909037); [Puthoff, Maccone & Davis, Eq. A-3](https://arxiv.org/abs/physics/0403064)
- **Static vacuum equation** (Eq. 61a): ∇²√K = (∇√K)²/√K, with solution √K = e^{GM/rc²} (Eq. 62a) — [Puthoff](https://arxiv.org/abs/gr-qc/9909037)
- Ibison writes the vacuum equation as ∇²K/K − (∇K/K)² = 0. Setting ψ = log K gives Laplace's equation ∇²ψ = 0, so K = ∏ exp(b_lm Y_lm r^{−(l+1)}) outside any source (his Eqs. 40–42) — [Ibison v3 §4.5 / v2 Eqs. 40–42](https://arxiv.org/abs/astro-ph/0302273v2)
- **Charged solution** (Eqs. 63–65; JBIS B4–B6): with a = GM/c², b² = Q²G/(4πε₀c⁴), √K = cosh(√(a²−b²)/r) + (a/√(a²−b²)) sinh(√(a²−b²)/r) for a > b; "For b² > a², the hyperbolic solutions turn trigonometric, and K can take on values K < 1" — [Puthoff](https://arxiv.org/abs/gr-qc/9909037); [JBIS App. B](https://arxiv.org/abs/astro-ph/0107316v1)
- **Classical tests as presented.**
  - Redshift Δω/ω ≈ −GM/Rc² (Eq. 22); Pound–Rebka form (Eq. 23).
  - Light bending α ≈ 4GM/Rc² (Eq. 29), via a wavefront-tilt argument with v_L = c/K.
  - Perihelion advance Δθ = 6π(GMm₀/ℓc)² per orbit (Eq. 40), from the free-particle Lagrangian with K = e^{2GM/rc²} (Eqs. 31–37).
  - Comparing expansions (Eqs. 41–46): "to the order of expansion shown, the two metric tensors are identical. Since the three classical tests of GR do not require terms beyond these explicitly displayed, the agreement … is accounted for equally".
  - [Puthoff](https://arxiv.org/abs/gr-qc/9909037)
- **Reissner–Nordström comparison** (Eqs. 66–71): the PV charged solution matches RN in isotropic coordinates to g₀₀ = 1 − 2a/r + (b²/a² + 2)(a/r)² and g_ii = −(1 + 2a/r) — [Puthoff](https://arxiv.org/abs/gr-qc/9909037)
- **Puthoff on strong fields** (footnote 18): "For increasingly larger departures from flatness, however, the two approaches … begin to diverge". He relates the exponential form to the "Einstein-Yilmaz form" and says that if Yilmaz's equations were accepted "then the PV-derived results would be applicable under strong-field conditions as well" — [Puthoff ref. 18](https://arxiv.org/abs/gr-qc/9909037)
- **Puthoff's stated scope** (Sec. VI): "Consideration was confined to cases of spherical symmetry, and important topics such as gravitational radiation and frame-dragging effects were not addressed" — [Puthoff](https://arxiv.org/abs/gr-qc/9909037)
- **Covariance.** Ibison: the action "is not invariant under arbitrary coordinate transformations, and therefore, unlike GR, the background coordinates here contain some physical significance". For matter and fields the PV action equals GR's in the metric ds² = c²dt²/K − K dx² (his Eq. 36). "Scalar PV is committed to an isotropic space", and only flat FLRW is encompassed — [Ibison](https://arxiv.org/abs/astro-ph/0302273v2)
- **Watt & Misner's scalar theory** classifies the same metric as a "stratified conformally flat (SCF)" theory, ds² = −e^{2Φ}dt² + e^{−2Φ}(dx² + dy² + dz²) (Eq. 2.2), with Φ = −M/r giving Eq. 2.23 (identical to PV). Their theory "differs from Ni's theory … only in using η^{µν} where Ni uses g^{µν}" in the kinetic term. Both share Ni's PPN parameters: "ξ = η = 0, γ = β = β1 = β2 = β3 = β4 = Δ2 = 1, Δ1 = −1/7" (Eq. 2.25). The theory "disagrees with the Earth rotation rate experiments" and "predicts an incorrect relative amount of dragging of inertial frames (g0i)". It shares these PPN values with "Rosen's two field variable theory with λ = 1" — [Watt & Misner](https://arxiv.org/abs/gr-qc/9910032)
- **PPN metric** (Will 2014): g₀ᵢ = −½(4γ + 3 + α1 − α2 + ζ1 − 2ξ)Vᵢ − ½(1 + α2 − ζ1 + 2ξ)Wᵢ − …. Lense–Thirring precession Ω_LT ∝ (1 + γ + α1/4) (Eq. 69). Current bounds (Table 4): γ−1 < 2.3×10⁻⁵ (Cassini), β−1 < 8×10⁻⁵, α1 < 10⁻⁴ (LLR) and 7×10⁻⁵ (PSR J1738+0333), α2 < 2×10⁻⁹ — [Will, Living Rev. Rel. 17, 4](https://arxiv.org/abs/1403.7377)
- **Yilmaz.** In the Einstein–Yilmaz equations "Einstein's equations are modified by inclusion of the stress-energy tensor of the gravitational field itself on the R.H.S." and "yield exponential solutions in the form derived here" — [Puthoff ref. 18](https://arxiv.org/abs/gr-qc/9909037)
- Ibison: PV shares with Yilmaz "both the exponential form of the vacuum metric … and the absence of black holes, though the formal relation … has not been investigated". In v3 he suggests Yilmaz as "a candidate for the generalized – anisotropic – version of PV" — [Ibison](https://arxiv.org/abs/astro-ph/0302273)
- **Exponential metric in GR.** It is the Einstein equation with "a negative kinetic energy massless scalar field, a 'ghost' or 'phantom' field": R_ab = −½∇_aΦ∇_bΦ with Φ = 2m/r (Eqs. 9.1–9.2). It is also a sub-case of the Brans class IV solution of Brans–Dicke theory — [Boonserm et al.](https://arxiv.org/abs/1805.03781)
- Makukov & Mychelkin: the Fisher, Janis–Newman–Winicour and Xanthopoulos–Zannias families "all three reduce to the same exponential metric provided that scalar charge is equal to central mass" — [Found. Phys. 50, 1346 (2020)](https://arxiv.org/abs/2009.08655)
- **Perihelion of S-stars** (Mychelkin et al. 2024). The exponential-minus-Schwarzschild perihelion difference is 5.43×10⁻¹⁰″ per orbit and 2.26×10⁻⁷″ per century for Mercury, and 0.0384″ per orbit for S2 (measurement uncertainty 4.60′ on 13.31′). That is "observationally imperceptible in practice" — [arXiv 2403.11610](https://arxiv.org/abs/2403.11610)

### Inferences
- **[DERIVED] Static metric in compiler form** (G = c = 1, (−,+,+,+)):
  - K = e^{2Φ}, ds² = −e^{−2Φ}dt² + e^{2Φ}δᵢⱼdxⁱdxʲ, with Φ = M/r for a point mass (Puthoff Eq. 44 rewritten).
  - The static vacuum equation (Eq. 61a) is ∇²Φ = 0 exactly, because ∇²√K − (∇√K)²/√K = √K ∇²Φ. This agrees with Ibison's Eq. 40.
  - Consequence: in PV, static vacuum fields superpose exactly in Φ = ½ ln K, e.g. Φ = Σ_a M_a/|x − x_a|. This is a snapshot only; such configurations are not in mechanical equilibrium.
- **[DERIVED] Departure from Schwarzschild, order by order** (isotropic coordinates, ε = M/r):
  - Schwarzschild: −g_tt = 1 − 2ε + 2ε² − (3/2)ε³ + …, g_ii = 1 + 2ε + (3/2)ε² + ….
  - PV: −g_tt = 1 − 2ε + 2ε² − (4/3)ε³ + …, g_ii = 1 + 2ε + 2ε² + ….
  - So β = γ = 1 exactly, and the first departure is in the O(ε²) spatial term. In the second-order parametrisation g_ii = 1 + 2γε + (3/2)δε², PV has δ = 4/3 against GR's δ = 1. That shifts second-order light bending (Q4).
- **[DERIVED, symbolic check] PV is Ni's stratified theory.** With u = ½ ln K and c = 1, Puthoff's K-field Lagrangian (Eq. 55) is exactly L_K = −(1/8πG)√(−g) g^{µν}∂_µu ∂_νu, evaluated with the PV metric itself, since √(−g) = K, g^{tt} = −K and g^{ij} = K⁻¹δ^{ij}. That is precisely the "g^{µν}" kinetic term Watt & Misner attribute to Ni's Lagrangian-based stratified theory. Matter couples to the same metric (Ibison Eq. 36). So PV's field equations coincide with Ni's, and PV inherits Ni's PPN set (Watt & Misner Eq. 2.25).
- **[DERIVED] α1 and α2.** Converting Δ1 = −1/7, Δ2 = 1 with the standard old-PPN convention g₀ᵢ = −(7/2)Δ1Vᵢ − ½Δ2Wᵢ (Thorne–Will 1971; not re-fetched) gives g₀ᵢ = ½(Vᵢ − Wᵢ). Matching to Will's g₀ᵢ (γ = 1, ξ = ζ1 = 0) gives **α2 = 0 and α1 = −8**, against |α1| < 10⁻⁴. A stratified PV with the cosmic rest frame as preferred frame is excluded by about five orders of magnitude, regardless of its exact static strong-field metric.
- **1PN observables.** Gravitational redshift, light deflection 4M/b, Shapiro delay (γ = 1) and perihelion advance (2 + 2γ − β = 3) are identical to GR for a static source in the preferred frame. Differences begin at 2PN (static) and at 1PN for moving sources (α1 and gravitomagnetism).

### Gaps
- No published PPN analysis of Puthoff's PV (as opposed to Ni's and Watt–Misner's theories) was found. The α1 = −8 result rests on my structural-equivalence derivation plus the Watt–Misner PPN table.
- Rosen's 1971 and 1973 theories: I did not verify whether their static solution is exactly the exponential metric. Watt & Misner state only shared PPN parameters, and Ernazarov's "Yılmaz–Rosen" naming is not proof.
- I did not access Dicke 1957 or 1961, so whether Dicke wrote the exponential form himself, or only the Lagrangian, is not verified.

## Q3. Where PV departs from GR: horizons, strong field and EHT, rotation and frame dragging, gravitational waves, cosmology

### Takeaway
- **Weak field:** solar-system statics are indistinguishable from GR.
- **Strong field:** the static PV object has no horizon. It is a traversable-wormhole geometry with a 4.6% larger critical curve (b_c = 2e M). That sits outside the Sgr A* EHT 1σ shadow band but inside 2σ.
- **Rotation:** PV has no rotating solution and no frame dragging, which contradicts Gravity Probe B.
- **Gravitational waves:** PV radiates one longitudinal scalar polarization at about 2/3 of the GR binary power, excluded by PSR 1913+16 and disfavoured by LIGO–Virgo polarisation tests.
- **Cosmology:** PV has no big bang, no nucleosynthesis and no radiation era.

### Cited Findings
**No horizon, wormhole throat**
- PV "does not admit event horizons outside the matter distribution … a star can grow to an arbitrary density without disappearing from view … PV does not admit black holes" — [Ibison §4.5](https://arxiv.org/abs/astro-ph/0302273v2)
- The area A(r) = 4πr²e^{2m/r} has its minimum at r = m with flare-out (Eqs. 2.1–2.3): "the exponential metric has a wormhole throat at r = m, with the region r < m corresponding to an infinite-volume 'other universe' that exhibits the 'underhill effect'; time runs slower on the other side". The areal coordinate r_s = r e^{m/r} has its minimum m·e at the throat. The explicit inversion is r = −m/W(−m/r_s), with W₀ outside and W₋₁ inside (Eqs. 3.8–3.14) — [Boonserm et al.](https://arxiv.org/abs/1805.03781)
- All curvature invariants are finite everywhere and decay to zero as r → ∞ and r → 0, e.g. Kretschmann 4m²(12r² − 16mr + 7m²)e^{−4m/r}/r⁸ (Eq. 4.9) — [Boonserm et al.](https://arxiv.org/abs/1805.03781)

**Photon sphere, ISCO, shadow**
- Unstable photon sphere at isotropic r = 2m, i.e. r_s = 2m e^{1/2} ≈ 3.2974m (Eq. 7.7). ISCO at r = (3 + √5)m ≈ 5.2361m, i.e. r_s ≈ 6.3379m (Eqs. 7.14–7.15), with L_min ≈ 3.523216m (Eq. 7.12) — [Boonserm et al.](https://arxiv.org/abs/1805.03781)
- Shadow: "for the antiscalar case … we find R_sh = 2eM = 5.437M, which … proves to be 5% larger than in the vacuum case" (3√3M = 5.196M). An independent mass measurement could distinguish the two — [Makukov & Mychelkin 2018](https://arxiv.org/abs/1809.05290)
- The ISCO frequency differs by 6.92%, "characterizing the upper cut-off in the gravitational wave spectrum" — [Makukov & Mychelkin 2018](https://arxiv.org/abs/1809.05290)
- Mychelkin et al. 2024: R_sh = 2eM, "no conclusion can be made until the mass of the central object is known with the accuracy an order of magnitude higher than the currently available" ("within a percent at most") — [arXiv 2403.11610](https://arxiv.org/abs/2403.11610)
- Manna et al. (wormhole version): the ISCO, MBO and photon-sphere radius are smaller than Schwarzschild's while the shadow is larger — [New Astron. 102, 102040 (2023), via search snippet only; paper not read](https://www.sciencedirect.com/science/article/abs/pii/S1384107623000416). This conflicts with Boonserm et al.'s areal values (photon sphere 3.297 > 3, ISCO 6.338 > 6) — [Boonserm et al.](https://arxiv.org/abs/1805.03781) — and is only consistent if Manna et al. compare isotropic PV radii (2, 5.236) against Schwarzschild areal radii (3, 6). My inference; not verified.

**EHT constraints**
- EHT Sgr A* Paper VI: "the observed image size is within ∼10% of the Kerr predictions". "A thermal surface can be ruled out and a fully reflective one is unlikely" — [EHT, ApJL 930, L17 (2022)](https://arxiv.org/abs/2311.09484)
- Sgr A* fractional deviation δ: Keck −0.04 (+0.09/−0.10), VLTI −0.08 (+0.09/−0.09). Averaged: −0.125 ≲ δ ≲ 0.005 (1σ) and −0.19 ≲ δ ≲ 0.07 (2σ). That translates to 4.55 ≲ r_sh/M ≲ 5.22 (1σ) and 4.21 ≲ r_sh/M ≲ 5.56 (2σ) (Eqs. 6–8). "The EHT image of Sgr A* places particularly stringent constraints on models predicting a shadow size larger than that of a Schwarzschild BH" — [Vagnozzi et al., CQG 40, 165007 (2023)](https://arxiv.org/abs/2205.07787)
- Psaltis et al.: shadow size probes "deviation parameters that control the second post-Newtonian and higher orders … inaccessible to weak-field tests" — [PRL 125, 141104 (2020)](https://arxiv.org/abs/2010.01055)
- Neither Vagnozzi et al. nor Aratore, Tsupko & Perlick (photon-ring gaps, 2024) treat the exponential metric explicitly — [2205.07787](https://arxiv.org/abs/2205.07787); [2402.14733](https://arxiv.org/abs/2402.14733)

**Rotation and frame dragging**
- Puthoff did not address frame dragging. Wikipedia (secondary source): "this theory exhibits no frame-dragging effects" and "requiring stratified-conformally flat metrics rules out the possibility of recovering the weak-field Kerr metric" — [gr-qc/9909037 §VI](https://arxiv.org/abs/gr-qc/9909037); [Wikipedia](https://en.wikipedia.org/wiki/Polarizable_vacuum)
- Watt & Misner: for gravitomagnetic forces "it will necessarily fail, as it allows no g0i metric components" — [Watt & Misner](https://arxiv.org/abs/gr-qc/9910032)
- Gravity Probe B agreed with GR "with a precision of 0.3 percent for the geodetic precession, and 20 percent for the frame-dragging effect" — [Will 2014](https://arxiv.org/abs/1403.7377)
- A rotating exponential metric exists only in the GR-plus-antiscalar reinterpretation. Makukov & Mychelkin's Eq. 57 (signature +−−−): ds² = e^{−A}(dt − W dφ)² − e^{A}ρ²(dr²/Δ + dθ² + sin²θ dφ²) + 2W(dt − W dφ)dφ, with A = 2Mr/ρ², ρ² = r² + a²cos²θ, W = a sin²θ, Δ = r² + a². They obtained it as a γ → ∞ limit of their rotating JNW form and via Newman–Janis. It has no horizon or ergosphere, and they state that lensing, geodetic and Lense–Thirring effects are "practically indistinguishable" from Kerr in weak fields — [Makukov & Mychelkin 2018](https://arxiv.org/abs/1809.05290)
- Mazharimousavi constructs a static axisymmetric (non-rotating) exponential metric within GR, interpolating between the Yilmaz exponential metric and Curzon–Chazy — [Phys. Dark Univ. 43, 101412](https://arxiv.org/abs/2309.02874)

**Gravitational waves**
- PV gravitational radiation (Ibison v3, §4): "Radiation is polarized along the direction of propagation; there is just one polarization degree of freedom". "The orbital decay due to radiation of a binary system is always close to 2/3 that predicted by GR", with ratio P_PV/P_GR = ½(51e⁴ + 396e² + 128)/(37e⁴ + 292e² + 96) (Eq. 69), exactly 2/3 at e = 0. "Since the observed decay rate of PSR 1913+16 agrees with the prediction of GR to better than 1% … it follows that PV is incompatible with observation" — [Ibison v3](https://arxiv.org/abs/astro-ph/0302273)
- Double pulsar: GR's quadrupole formula validated "at a level of 1.3×10⁻⁴ (95% conf.)" — [Kramer et al., PRX 11, 041050 (2021)](https://arxiv.org/abs/2112.06795)
- GW170814: "Bayes' factors of more than 200 and 1000 in favor of the purely tensor polarization against purely vector and purely scalar, respectively" — [LIGO–Virgo, PRL 119, 141101 (2017)](https://arxiv.org/abs/1709.09660)
- GW170817: the speed of gravity differs from light by between −3×10⁻¹⁵ and +7×10⁻¹⁶ of c — [ApJL 848, L13 (2017)](https://arxiv.org/abs/1710.05834)
- Prior-geometric theories with a flat background "predict 'preferred-frame' effects, that have been tightly constrained". Rosen's bimetric theory "suffered a terminal blow" from dipole radiation in PSR 1913+16. "A wide class of alternative theories also fails the binary pulsar test because of dipole gravitational radiation" — [Will 2014](https://arxiv.org/abs/1403.7377)

**Cosmology**
- PV gives a Friedmann-like equation λ(3c²/8πG)(da/dτ)² = ρ_v a² + ρ_m/a + ρ_r/a² − ρ_Σ with λ = −1/3 (GR: λ = 1) (Eq. 11). "PV cosmology has no big bang". "The initial scale factor is too large for a Baryon, Lepton, or radiation era". "PV can explain neither present proportions of light elements nor the cosmic microwave background". Only the flat FLRW metric is encompassed. Best fits require Ω_m near the luminous density, i.e. no dark matter — [Ibison](https://arxiv.org/abs/astro-ph/0302273v2)
- Yilmaz cosmology in the flat case "is consistent only with either a completely empty universe or a negative energy vacuum that decays to produce a constant density of matter" — [Ibison, CQG 23, 577 (2006)](https://arxiv.org/abs/0705.0080)

### Inferences
- **[DERIVED] EHT placement.** PV's δ = 2e/(3√3) − 1 = +0.0463 (r_sh = 5.4366M). That is above the Vagnozzi 1σ upper bound (5.22M) and inside the 2σ band (≤ 5.56M). PV is mildly disfavoured but not excluded by Sgr A*. Three caveats:
  - The EHT ring-to-shadow calibration used black-hole GRMHD libraries.
  - A horizonless PV object can show emission from matter inside the throat (Q4).
  - The mass prior comes from S-star orbits, which PV reproduces at 1PN, so the comparison is self-consistent.
- **[DERIVED] Frame dragging.** With γ = 1 and α1 = −8, Will's Eq. 69 gives (1 + γ + α1/4) = 0: zero Lense–Thirring precession. That agrees with the "no g₀ᵢ" statements above. A 20%-precision GP-B measurement consistent with GR excludes zero at roughly 5σ. Robertson's exponential-metric prediction of 1/4 of GR is likewise disfavoured.
- **[DERIVED from Ibison Eq. 69]** P_PV/P_GR = 0.673 for Hulse–Taylor (e = 0.6171) and 0.667 for the double pulsar (e = 0.0878). The double pulsar agrees with GR to 1.3×10⁻⁴, so on Ibison's analysis PV is off by about 2500 times the 95% bound.
- **[DERIVED] Propagation speed.** Because the K-field kinetic term is √(−g)g^{µν}∂u∂u in the PV metric, K-waves follow the null cones of the same metric light uses (local speed c/K in background coordinates, c locally). PV therefore passes the GW170817 speed test while failing polarisation and power.
- A "Kerr analogue" for warp-sim has to come from outside PV. The only published rotating exponential metric (Makukov & Mychelkin Eq. 57) is the GR-plus-phantom reinterpretation, not Puthoff's theory, and its field-equation status is doubtful (Q4).

### Gaps
- No published PV calculation of monopole or dipole radiation, or of strong-field (neutron-star) sensitivities, was found. Ibison's 2/3 result is quadrupole-order only.
- No EHT or ngEHT analysis of the exponential metric specifically was found; the δ placement above is my mapping onto Vagnozzi et al.'s generic bounds.
- No GRMHD or emission modelling of accretion onto a PV or exponential-wormhole object was found. The "thermal surface" EHT argument does not map directly onto PV's throat-plus-infinite-redshift interior.

## Q4. Closed-form observables of the static PV (exponential) metric vs Schwarzschild (G = c = M = 1)

### Takeaway
All headline strong-field numbers have closed forms:

| Quantity | PV (exponential) | Schwarzschild |
|---|---|---|
| Critical impact parameter b_c | 2e ≈ 5.43656 (+4.63%) | 3√3 ≈ 5.19615 |
| Photon sphere | iso r = 2, areal 2√e ≈ 3.2974 | areal 3 |
| ISCO | iso 3+√5, areal 6.33794 | areal 6 |
| Ω_ISCO | 0.063333 (−6.92%) | 0.068041 |
| Max static redshift outside the throat | 1+z = e (finite) | unbounded at horizon |
| Weak deflection | 4ε + 4πε² + 48ε³ | 4ε + (15π/4)ε² + (128/3)ε³ |

The photon-ring Lyapunov exponent per half orbit is exactly π in both, so sub-ring brightness ratios are identical and only the ring scale and the b̄ offset differ.

### Cited Findings
- Exponential-metric null effective potential V₀ = e^{−4m/r}L²/r², with a single peak at r = 2m, V₀,max = L²/(2me)² (Eq. 7.7). Timelike circular orbits L_c = r_c e^{m/r_c}√m/√(r_c − 2m) (Eq. 7.11). Circular orbits exist down to r = 2m. ISCO at r = (3 + √5)m (Eq. 7.14) and r_s,ISCO ≈ 6.337940263m (Eq. 7.15) — [Boonserm et al.](https://arxiv.org/abs/1805.03781)
- Effective refractive index n(r) = e^{2m/r}, "well defined all the way down to r = 0". After dropping the conformal factor, photon propagation is governed by dŝ² = −e^{−4m/r}dt² + dx² + dy² + dz² (Eqs. 6.1–6.4). Schwarzschild's isotropic index is (1 + m/2r)³/|1 − m/2r| (Eq. 6.5) — [Boonserm et al.](https://arxiv.org/abs/1805.03781)
- Ricci: R^a_b = −(2m²e^{−2m/r}/r⁴)diag{0,1,0,0}. Einstein: G^a_b = (m²e^{−2m/r}/r⁴)diag{1,−1,1,1} (Eqs. 4.6–4.8). Riemann and Weyl components: Eqs. 4.1–4.5 — [Boonserm et al.](https://arxiv.org/abs/1805.03781)
- Regge–Wheeler potentials (inverse Cowling) with tortoise dr_* = e^{2m/r}dr: V_S = e^{−4m/r}[ℓ(ℓ+1) + (S² − 1)((1 − m/r)² − 1)]/r² (Eq. 8.8). The spin-1 potential peaks at r = 2m (Eq. 8.17) — [Boonserm et al.](https://arxiv.org/abs/1805.03781)
- Shadow impact parameter 2eM = 5.437M against 3√3M — [Makukov & Mychelkin 2018](https://arxiv.org/abs/1809.05290); [Mychelkin et al. 2024](https://arxiv.org/abs/2403.11610)
- Ω_ISCO(Schwarzschild) = 0.0680414/M and a 6.92% PV difference — [Makukov & Mychelkin 2018](https://arxiv.org/abs/1809.05290)

### Inferences
All **[DERIVED]**, G = c = M = 1, isotropic radius r, areal radius R = r e^{1/r}, and ε = M/b.

- **Critical curve.** h(r) = √(g_θθ/(−g_tt)) = r e^{2/r} has its minimum at r = 2, so b_c = 2e = 5.436564 against 3√3 = 5.196152: ratio 1.046267.
- **Shadow for a static observer at isotropic r_O.** sin θ_sh = h(2)/h(r_O) = 2e/(r_O e^{2/r_O}). Schwarzschild at areal R_O: sin θ_sh = 3√3√(1 − 2/R_O)/R_O. At equal areal radius:

  | Observer areal radius | PV (iso r_O) | Schwarzschild | Ratio |
  |---|---|---|---|
  | R_O = 10 | 29.087° (r_O = 8.94194) | 27.695° | 1.0503 |
  | R_O = 20 | 14.944° | 14.269° | 1.0473 |
  | R_O = 1000 | 0.31118° | 0.29742° | 1.04627 |

  Use r_O = −1/W₀(−1/R_O) (Boonserm Eq. 3.13) to place the PV camera at the same areal radius as the Kerr–Schild Schwarzschild camera.
- **Ray classes.**
  - b > b_c: the ray turns at the outer root of r e^{2/r} = b.
  - b < b_c: no turning point. The ray crosses the photon sphere and the throat and runs to r → 0. Since AB = 1, dr/dλ → E there, so it arrives in finite affine parameter but infinite coordinate time (dt/dλ = E e^{2/r}), and the local frequency diverges as e^{1/r}.
  - The interior of the critical curve is therefore black unless emitters sit at finite r inside the throat, which stay visible with redshift 1+z = e^{1/r_e}.
  - In warp-sim terms these rays should terminate with a dedicated class (e.g. THROAT_SINK) below a cut radius, not CAPTURED.
- **Strong-deflection limit** (Bozza form α ≈ −ā ln(b/b_c − 1) + b̄).
  - Tsukamoto's coefficient formula ā = √(2B_mA_m/(C″_mA_m − C_mA″_m)) gives **ā = 1** exactly for PV, the same as Schwarzschild.
  - Numerically **b̄ = −0.46582** (PV) against −0.40023 (Schwarzschild, matching Bozza's −0.4002).
  - Lyapunov exponent λ = 1/(2e) = 0.183940 (Schwarzschild 1/(3√3) = 0.192450).
  - Half-orbit exponent γ_L = λπb_c = π in both, so successive photon sub-rings are demagnified by e^{−π} in both.
  - First relativistic ring offset (b₁ − b_c)/b_c ≈ e^{b̄−2π}: 1.172×10⁻³ (PV) against 1.252×10⁻³ (Schwarzschild).
- **Weak deflection.** Exact integral: α(b) = 2∫₀^{u₀} du/√(e^{4u}/b² − u²) − π, with u₀e^{−2u₀} = 1/b.
  - Fitted series: α = 4ε + 4πε² + 48ε³ + O(ε⁴) (coefficients 4.0, 12.5663706, 47.99999999). The same fit returns Schwarzschild's 4, 15π/4, 128/3.
  - The second-order coefficient agrees with the 2PN form π(2(1+γ) − β + ¾δ) with δ = 4/3 (formula recalled, not re-fetched).
  - Sample deflections:

    | b | PV (rad) | Schwarzschild (rad) |
    |---|---|---|
    | 6 | 1.99975 | 1.71939 |
    | 8 | 0.90517 | 0.85873 |
    | 10 | 0.61044 | 0.59040 |
    | 20 | 0.23903 | 0.23614 |
    | 50 | 0.085446 | 0.085083 |

  - Solar grazing: the PV−GR difference (π/4)ε² is 0.73 µas, against a 10.9 µas total second-order term.
- **Circular orbits.** Ω² = A′/C′ = e^{−4/r}/(r²(r − 1)).
  - At the ISCO: Ω = 0.0633326 (−6.92%), E = 0.945213, L = 3.523216 (Boonserm's value), radiative efficiency 1 − E = 5.479% (Schwarzschild 5.719%).
- **Static redshift.** 1+z = e^{1/r_e − 1/r_o} exactly; with Puthoff's c, (1+z) = e^{GM/(c²r_e)}.
  - At the photon sphere: e^{1/2} = 1.64872 (Schwarzschild √3 = 1.73205).
  - At the ISCO: 1.21044 (Schwarzschild 1.22474).
  - At the throat: e = 2.71828. The PV maximum outside the throat is finite.
- **Travel time.** First-order Shapiro delay is identical (γ = 1). Exact radial coordinate travel time is ∫e^{2/r}dr, from c_coord = 1/K.

### Gaps
- I could not read Manna et al. 2023 (paywalled), so I could not compare my ā = 1 and b̄ = −0.46582 against their published strong-lensing coefficients. The values are my numerics only.
- I found no published closed form for b̄ (PV) or for the third-order weak-deflection coefficient 48. Both are numerical fits.
- No published finite-distance shadow formula specific to PV was found. The sin θ_sh formula is the standard static-observer construction applied by me.

## Q5. Published critiques and responses

### Takeaway
The substantive critiques are:
- **Ibison (Puthoff's colleague):** PV is not generally covariant, fails cosmology, and predicts 2/3 of the observed binary-pulsar decay.
- **Watt & Misner:** the stratified theory class fails preferred-frame and gravitomagnetic tests.
- **Will's Living Review:** prior-geometric and dipole-radiating scalar theories are generically excluded.
- **Boonserm, Ngampitipan, Simpson & Visser (2018):** exponential-metric advocates missed that it is a traversable wormhole sourced in GR by a phantom field.
- **Misner on Yilmaz:** the parallel exponential-metric theory has a broken Newtonian limit for fluids.

I found no published Puthoff reply to any of them.

### Cited Findings
- **Ibison 2003/2004.** "Before it can be taken seriously, PV must survive much more detailed investigation". Results: PV lacks BBN, radiation era and thermal CMB; it is not covariant; its binary radiation is 2/3 of GR, "incompatible with observation". The suggested fix is an anisotropic (Yilmaz-like) generalisation with two transverse polarisations — [Ibison](https://arxiv.org/abs/astro-ph/0302273)
- **Watt & Misner 1999.** They built the same-metric scalar theory explicitly as a cheap numerical-relativity testbed, not as a viable theory. It "does not generate results which are exactly identical quantitatively to those of general relativity". It fails Earth-rotation (preferred-frame) and frame-dragging tests. "We have found no solutions in this SCF scalar theory that approximate the cosmological models in general relativity". Its ISCO circumference is 12.6759πM against GR's 12πM, "a difference of only 5.63%" — [Watt & Misner](https://arxiv.org/abs/gr-qc/9910032)
- **Will (Living Review).** Nordström's conformally flat scalar theory satisfies SEP but "violates experiment by predicting no deflection of light". Prior-geometric theories predict tightly constrained preferred-frame effects. Rosen's bimetric theory was killed by dipole radiation in 1979 — [Will 2014](https://arxiv.org/abs/1403.7377)
- Watt & Misner on conformally flat scalar theories: "all conformally flat theories must predict zero light deflection" because Maxwell's equations are conformally invariant. Stratified theories avoid this by a preferred frame, which "obviously destroys Lorentz invariance" — [Watt & Misner](https://arxiv.org/abs/gr-qc/9910032)
- **Boonserm et al. 2018.** "The theoretical 'justifications' advanced for considering this particular space-time metric are often rather dubious". "The proponents … have failed to note that instead one is dealing with a traversable wormhole". "If one wishes to replace all the black hole candidates astronomers have identified with traversable wormholes, then certainly a careful phenomenological analysis … should be carried out". "Perhaps most ironically … the exponential metric has a natural interpretation in terms of general relativity coupled to a phantom scalar field". The null Ricci convergence condition is violated: R_ab t^a t^b = −(2m²/r⁴)(t^r)² ≤ 0 (Eqs. 5.2–5.3) — [Boonserm et al.](https://arxiv.org/abs/1805.03781)
- **Misner 1999 on Yilmaz.** With Yilmaz's sign choice, "the Euler hydrodynamic equation in the Newtonian limit is modified to remove all gravitational forces. This allows, e.g., a solar system in which the Sun and the planets are permanently at rest, but does not explain how fluid bodies such as the Sun or Jupiter could form". Alley, Aschan & Yilmaz replied that the claim "is based on a false premise" (gr-qc/9506082). Fennelly & Pavelle wrote "Nonviability of Yilmaz' gravitation theories" (preprint 1976) — [Misner, Nuovo Cim. B 114, 1079](https://arxiv.org/abs/gr-qc/9504050); [Alley et al.](https://arxiv.org/abs/gr-qc/9506082); [Boonserm ref. 6](https://arxiv.org/abs/1805.03781)
- **Wikipedia summary** (secondary): "not a viable theory of gravitation since it violates observational and theoretical requirements"; "it is widely accepted that no scalar theory of gravitation can reproduce all of general relativity's successes" — [Wikipedia](https://en.wikipedia.org/wiki/Polarizable_vacuum)
- **Conflicting claim.** Ernazarov 2025 says the exponential metric is "ruled out by solar system tests", while Boonserm et al. and Makukov & Mychelkin say it passes all lowest-order weak-field tests — [Ernazarov](https://arxiv.org/abs/2511.13471); contradicted by [Boonserm et al.](https://arxiv.org/abs/1805.03781) and [Makukov & Mychelkin](https://arxiv.org/abs/1809.05290)
- **Ibison's dissent.** Ibison withdrew the arXiv JBIS preprint because he "does not subscribe to some of the speculations in this document" — [arXiv](https://arxiv.org/abs/astro-ph/0107316)

### Inferences
- **Resolving the Ernazarov conflict.** The static exponential metric passes 1PN tests (β = γ = 1). PV as a theory fails preferred-frame α1 tests (Q2 derivation). That is plausibly what "ruled out by solar system tests" refers to, but Ernazarov's own reasoning was not checked.
- Puthoff's 2002 text pre-empts critics by framing PV as "a heuristic tool" that reproduces GR "to appropriate order". Its strong-field and dynamical claims stand or fall with the Yilmaz programme (footnote 18), which Misner and others contest.

### Gaps
- No Puthoff reply to Ibison 2003/2004, Watt & Misner, or Boonserm et al. 2018 was found in arXiv, INSPIRE or web search. A reply in non-indexed venues cannot be excluded.
- I found no journal comment specifically on Puthoff's Found. Phys. paper. Visser's critique targets the exponential metric generally, not Puthoff by name; the Boonserm paper does not cite Puthoff.

## Q6. Metric engineering (K < 1) in ADM terms; Lorentzian status; GR stress-energy and energy conditions

### Takeaway
A PV region is exactly an ADM data set with zero shift, lapse α = K^{−1/2} and conformally flat spatial metric γᵢⱼ = Kδᵢⱼ. It is Lorentzian for every K > 0. A K < 1 region has α > 1 (faster clocks, blueshift), coordinate light speed 1/K > 1, and less proper volume than coordinate volume. It needs no CTCs and is statically chronology-safe.

GR assigns such a region a negative Eulerian energy density at its core and a NEC violation. Any compactly supported K ≠ 1 region must have ρ < 0 somewhere. In PV's own bookkeeping, K < 1 comes from electromagnetic energy (over-charged sources), which in GR is the ordinary Reissner–Nordström Q²/r² clock speed-up at leading order.

### Cited Findings
- **Puthoff's K < 1 table** (JBIS Table 2, "engineered metric", K ≤ 1): velocity of light > c; mass decreases; "blueshift toward higher frequencies"; clocks run faster; higher energy states; objects expand. "The local velocity of light (as seen from a reference frame at infinity) is increased". "The required energy densities exceed by many orders of magnitude values achievable with existing engineering techniques" — [JBIS v1](https://arxiv.org/abs/astro-ph/0107316v1)
- **Mechanism.** JBIS Appendix B: K < 1 is reached in the charged solution when b² > a², where "the hyperbolic solutions turn trigonometric". In the PV field equation, "EM field effects can counteract gravitational field effects", discussed as "electrogravitic repulsion" — [JBIS App. B](https://arxiv.org/abs/astro-ph/0107316v1); [Puthoff Sec. IV–V](https://arxiv.org/abs/gr-qc/9909037)
- **Locally measured light speed** remains c (Eq. 15). The superluminality is relative to the background frame at infinity — [Puthoff](https://arxiv.org/abs/gr-qc/9909037)
- **Uniform fields raise K, not lower it.** Levi-Civita PV solutions: inside a solenoid, √K = α cos βz with α²β² = 4πGB²/(µ₀c⁴), K ≈ 1 + (2πGB²/µ₀c⁴)[(L/2)² − z²] (Eqs. 2–6); between charged plates, √K = α sech βz, K ≈ 1 + (2πε₀GE²/c⁴)[(L/2)² − z²] (Eqs. 9–13). In both, light is slowed and transit time grows (Eqs. 8, 15) — [Puthoff, Maccone & Davis](https://arxiv.org/abs/physics/0403064)
- **Exterior stress-energy in GR.** The exponential exterior's Einstein tensor G^a_b = (m²e^{−2m/r}/r⁴)diag{1,−1,1,1} (Eq. 4.8) is a phantom scalar stress tensor (Eq. 9.2) — [Boonserm et al.](https://arxiv.org/abs/1805.03781)
- Ernazarov: "all energy conditions are violated" in the Yılmaz–Rosen metric, and the scalar is phantom-like — [arXiv 2510.21625](https://arxiv.org/abs/2510.21625)

### Inferences
**ADM mapping [DERIVED, from Puthoff Eqs. 17–19]**
- α = K^{−1/2} = e^{−Φ}, βⁱ = 0, γᵢⱼ = Kδᵢⱼ = e^{2Φ}δᵢⱼ, det g = −α²det γ = −K² < 0.
- Lorentzian iff 0 < K < ∞. Static, so extrinsic curvature K_ij = 0 and the momentum constraint is satisfied trivially.
- Coordinate light speed α/√K = 1/K and isotropic optical index n = K. Puthoff's c/K is literally the ADM coordinate speed.
- A K < 1 lobe is a positive lapse lobe (α > 1) plus a conformal spatial factor below 1. The two must be tied (α²·K = 1) to stay inside PV.
- The design's lapse lobe alone (flat γ) is not PV: with α = e^{−M/r} it bends light by 2M/b, half the GR/PV value (numerically 2.0003M/b at b = 10⁴M). That is the "Soldner/Einstein-1911" half.
- Warp-sim's composition rule ("the spatial metric is the background's, or the routing shell's in its support") has no slot for a conformal factor. A PV entity needs either:
  1. a new conformal-factor lobe, composed multiplicatively (γ = e^{2ΣΦ}γ_bg, α = α_bg e^{−ΣΦ}; additive in Φ), or
  2. the routing shell's "replace γᵢⱼ in support" mechanism.

  Validity is automatic: positive lapse and positive-definite γ for any finite Φ.

**Causality [DERIVED]**
- A static K < 1 region keeps a global time function with positive lapse, so the design's chronology check passes.
- Signals crossing it arrive early: coordinate travel-time change Δt ≈ ∫(K − 1) dl < 0 along a straight path, a "Shapiro advance". The diff harness's travel-time column would show this directly.
- Two K < 1 regions in relative motion would be "superluminal legs" and are CTC-capable by composition, which the design's Mode A already flags.

**GR stress-energy of a general PV region [DERIVED; SymPy-verified for arbitrary Φ(x,y,z); reduces to Boonserm Eq. 4.8 for Φ = M/r]**
- Eulerian energy density: ρ = −G^t_t/8π = −(1/8π)e^{−2Φ}(2∇²Φ + |∇Φ|²).
- Stresses: T^i_j = (1/8π)e^{−2Φ}(δ^i_j|∇Φ|² − 2∂ᵢΦ∂ⱼΦ); T^t_i = 0.
- Equivalently, the Hamiltonian constraint with ³R = −e^{−2Φ}(4∇²Φ + 2|∇Φ|²).
- Radial null energy condition: ρ + p_r = −(1/8π)e^{−2Φ}(2∇²Φ + 2(∂_rΦ)²).
- Outside a PV star (∇²Φ = 0): ρ = −M²e^{−2M/r}/(8πr⁴) < 0 and ρ + p_r < 0 everywhere. The integrated exterior Eulerian energy over proper volume (√γ = e^{3Φ}) from the stellar radius r_s outward is **E_ext = −(M/2)(e^{M/r_s} − 1)**. For the Sun that is −1.9×10⁴¹ J, comparable to the Newtonian binding energy 2.3×10⁴¹ J.

**Compactly supported PV lobes [DERIVED]**
- With ψ = e^{Φ/2}, time-symmetric data give M_ADM = ∫ψ⁵ρ d³x = 0 when Φ vanishes outside a ball. So ρ must change sign: every compact K ≠ 1 lobe violates WEC somewhere.
- Gaussian K < 1 lobe Φ = −ε e^{−r²/σ²}:
  - Core density ρ(0) = −3ε e^{2ε}/(2πσ²) < 0, and radial NEC is violated at the core.
  - Net proper-volume energy is +3√(2π)ε²σ/32 at O(ε²): a negative core inside a positive shell.
- SI scale: ε = 0.01 (1% faster clocks), σ = 10 m gives |ρ(0)| ≈ 5.9×10³⁹ J/m³ ≈ 6.6×10²² kg/m³ equivalent; with σ = 1 km, about 6.6×10¹⁸ kg/m³ (scales as ε/σ²). These numbers feed warp-sim's Mode A exotic-budget readout.

**PV's own K < 1 route [DERIVED from Puthoff Eq. 64b; SymPy confirms both branches solve it]**
- For b > a: √K = cos(s/r) + (a/s) sin(s/r), s = √(b² − a²).
- K < 1 for r < s/(2 arctan(a/s)), and K → 0 at r₀ = s/(π − arctan(s/a)), a zero-area singular sphere where α → ∞.
- Pure charge (a = 0): K = cos²(b/r) < 1 everywhere, K = 0 at r = 2b/π, K ≈ 1 − b²/r² far out. With b = Q·8.62×10⁻¹⁸ m/C, getting K = 0.99 at 10 m needs Q ≈ 1.2×10¹⁷ C (E ≈ 10²⁵ V/m).
- Because PV matches RN to O(1/r²) (Puthoff Eqs. 67–71), GR's RN gives the same leading-order clock speed-up 1 + Q²/r² near a pure charge. So the K < 1 effect from charge is not a PV-specific prediction.
- Optically the pure-charge K < 1 region is a strong diverging lens (n = K → 0 inward). Numerical deflections (negative = away from the lens), with turning radius r_turn:

  | Impact parameter p | Deflection | r_turn |
  |---|---|---|
  | 0.2b | −122.4° | 0.921b |
  | 0.5b | −89.5° | — |
  | 1b | −57.9° | — |
  | 5b | −6.5° | — |
  | 10b | −1.75° | — |

  The center therefore acts like a convex mirror: near-axis pixels see the sky behind the observer, and only exactly radial rays reach the K = 0 sphere.

### Gaps
- I found no published GR energy-condition analysis of Puthoff's engineered K < 1 regions specifically. The formulas above are my derivations; the exterior case matches Boonserm Eq. 4.8.
- I found no published ray-traced image of any PV K < 1 region. The diverging-lens and mirror description is from my 1D deflection integrals, not a render.

## Q7. Relevance to warp-sim: validation scene, entity family, compiler-ready formulas, limits

### Takeaway
PV is cheap and valuable as a second known-answer strong-field scene. It is horizonless and static, has closed-form b_c = 2e, photon sphere, ISCO, Ω_ISCO and redshifts, and an exact optical-index form. Side by side with Schwarzschild it shows a 4.6% larger ring with the same sub-ring decay. As an entity family ("PV lobe" from one scalar Φ) it fills a gap in the design: tied lapse plus conformal-spatial lobes, isotropic index n = e^{2Φ}, Lorentzian by construction. It must be labelled a refuted alternative theory (preferred frame, no frame dragging, 2/3 pulsar decay, 1σ EHT tension). Its rotating extension is not a solution of any clean field equation, and in GR its stress-energy is exotic.

### Cited Findings
- **Design context.** warp-sim requires known-answer gates (Schwarzschild against Bruneton/Darwin/Gyoto and b_c = 3√3M, then Kerr) before any sculpted metric. Its open-metric-space premise admits "parametric families … and metrics with no known source" with energy conditions shown "as diagnostics, never used as vetoes". Lobes compose in ADM terms: shift lobes add to the background shift, lapse lobes add to the background lapse, and "the spatial metric is the background's (or the routing shell's in its support)" — [warp-sim design doc, Premises 2 and 6 and "Metric composition rule for sculpted lobes"](/Users/erik/conductor/workspaces/warp-sim/port-louis/docs/designs/warp-sim.md) (local repository file)
- **Optical form.** The exponential metric's null geodesics are those of dŝ² = −e^{−4m/r}dt² + δᵢⱼdxⁱdxʲ, i.e. index n = e^{2m/r}, defined down to r = 0 (Eqs. 6.1–6.4) — [Boonserm et al.](https://arxiv.org/abs/1805.03781)
- **Rotating candidate.** Makukov & Mychelkin's Eq. 57 rotating antiscalar metric is horizon- and ergosphere-free, "for all r > 0 none of the metric coefficients vanishes or blows up" — [Makukov & Mychelkin 2018](https://arxiv.org/abs/1809.05290)
- **External cross-checks.** Watt & Misner give an independent ISCO circumference check for the identical metric: 12.6759πM, i.e. R_ISCO = 6.33794M — [Watt & Misner](https://arxiv.org/abs/gr-qc/9910032); Boonserm et al. give r_s,ISCO ≈ 6.337940263m and r_s,ps ≈ 3.297442542m — [Boonserm et al.](https://arxiv.org/abs/1805.03781)

### Inferences
**Compiler-ready PV provider [DERIVED; Christoffels SymPy-verified]**
Generator: scalar Φ(x) with K = e^{2Φ}. Point mass Φ = M/r, ∂ᵢΦ = −Mxᵢ/r³, ∂ᵢ∂ⱼΦ = M(3xᵢxⱼ − r²δᵢⱼ)/r⁵. Multi-source static PV vacuum: Φ = Σ M_a/|x − x_a|. Charged: Φ = ln[cos(s/r) + (a/s)sin(s/r)] or the cosh/sinh branch. Engineered lobe: Φ = −ε f(|x − x₀|/σ).

| Component | Expression |
|---|---|
| ADM | α = e^{−Φ}, β = 0, γᵢⱼ = e^{2Φ}δᵢⱼ |
| Metric | g_tt = −e^{−2Φ}, g_ti = 0, g_ij = e^{2Φ}δᵢⱼ |
| Inverse | g^tt = −e^{2Φ}, g^ij = e^{−2Φ}δ^{ij} |
| Christoffels | Γ^t_{ti} = −∂ᵢΦ; Γ^i_{tt} = −e^{−4Φ}∂ᵢΦ; Γ^i_{jk} = δ^i_j∂_kΦ + δ^i_k∂_jΦ − δ_{jk}∂_iΦ; all others 0 |
| Tier 2 | Einstein tensor and ρ, T^i_j as in Q6; Kretschmann from Boonserm Eq. 4.9 for Φ = M/r |
| Frequency | static-observer ratio ν_obs/ν_em = e^{Φ(x_obs) − Φ(x_em)}; general observer: −p_µu^µ with p_t = −E conserved |

**GPU fast path [DERIVED]**
- Conformal invariance of null geodesics gives ĝ = −e^{−4Φ}dt² + δ. Hamiltonian H = ½(−e^{4Φ}E² + |p|²), so ẋ = p and ṗ = 2E²e^{4Φ}∇Φ (= ½E²∇n²).
- The state is 6 numbers (E is conserved, t is optional), with no Christoffel table.
- This is an independent second formulation, usable as a CI self-consistency test against the full 4D Christoffel integration of the same metric.

**Numerics and validity [DERIVED]**
- f32 overflow: e^{4Φ} exceeds f32 range for r < 4M/88.7 ≈ 0.045M, and e^{2Φ} for r < 0.0225M.
- Set a cut radius around r_cut ≈ 0.1M and classify rays with b < b_c reaching it as THROAT_SINK (infinite-redshift interior, dark unless emitters lie inside).
- The isotropic Cartesian chart is a valid global horizon-free chart for r > 0, so no Kerr–Schild form is needed.
- For side-by-side scenes, match cameras at equal areal radius via r_O = −M/W₀(−M/R_O) and use the same Kepler mass M.

**Validation-scene targets [DERIVED]**
- Critical curve b_c = 2e·M (relative 1e-6 achievable).
- Shadow angle 2eM/(r_O e^{2M/r_O}).
- Photon sphere r = 2M (areal 2√e·M).
- Ω_ISCO = 0.0633326/M; E_ISCO = 0.945213.
- Static redshifts e^{M/r}.
- Weak deflection 4ε + 4πε² + 48ε³.
- Strong-deflection ā = 1, b̄ = −0.46582; sub-ring ratio e^{−π} identical to Schwarzschild.
- External published cross-checks: b_c, photon sphere, ISCO, L_ISCO (Boonserm et al.; Makukov & Mychelkin; Watt & Misner). The rest are internal analytic or numerical goldens.
- The PV-vs-Schwarzschild image pair is a credibility figure: same weak-field lensing, different ring size, identical ring self-similarity, a dark interior for a different reason (throat sink versus horizon), and redshift capped at e outside the throat.

**Entity-library mapping [DERIVED]**
- A "PV lobe" (strength ε, radius σ, wall), tied α = e^{−Φ}, γ = e^{2Φ}δ, isotropic index n = e^{2Φ}:
  - ε > 0 (K < 1): diverging lens, faster clocks, blueshift into the lobe, Shapiro advance.
  - ε < 0 (K > 1): converging lens, slower clocks, more proper volume (a mild Van-Den-Broeck-like "bigger inside").
- It is isotropic, so it cannot produce the anisotropic routing the T1 "sky where the hull is" claim needs. It enlarges the T1 search space only by scalar-index profiles, distinct from the routing shell.
- Mode A would correctly show negative core energy density and NEC violation, with SI magnitudes from the Q6 formulas.

**Limits to state in the UI or explainer [DERIVED / inference]**
1. PV the theory is observationally excluded:
   - α1 = −8 against 10⁻⁴;
   - no frame dragging against GP-B;
   - binary-pulsar decay 0.67× GR against 1.3×10⁻⁴;
   - pure-scalar polarisation disfavoured (Bayes factor > 1000);
   - no BBN or CMB.
   Rendering the exponential metric is legitimate under warp-sim's open-metric premise, but it should be labelled "alternative-theory or phantom-sourced metric", not "what PV predicts nature does".
2. In GR the exterior is phantom-sourced, so warp-sim's GR-based diagnostics will show exotic matter around even a "PV star". That is consistent with Boonserm et al., not a bug.
3. No PV Kerr exists. The Makukov–Mychelkin rotating metric (Eq. 57) fails a clean field-equation check: my numerical Ricci evaluation (code validated by recovering R_µν = 0 for Kerr to 10⁻¹³⁸) gives R_tt ≠ 0 (≈ 5×10⁻⁴ at sample points), so it cannot satisfy R_µν = −½∂_µΨ∂_νΨ for any stationary Ψ. It is renderable only as a phenomenological metric.
4. Puthoff's "superluminal" K < 1 is coordinate-only: locally measured c is unchanged (his Eq. 15). Any "faster travel" output should be shown as arrival-time advance against flat space, not as local superluminality.
5. The rendered dark interior depends on what emits inside the throat. EHT-style comparisons need the throat-sink class plus a source model, which no published GRMHD study supplies.

### Gaps
- No external code (Gyoto, kgeo, Gradus.jl, PyGRO) ships the exponential metric as a built-in that I verified. PyGRO or Gyoto could take it as a user line element, but I did not confirm this.
- Whether Makukov & Mychelkin Eq. 57 solves some other field equation (for example with additional non-scalar stresses) was not investigated. My check covers only the massless (phantom) scalar form; a transcription error in their Eq. 57 cannot be fully excluded, though the γ = 1 (Kerr) member of their same family transcribes and checks correctly.
- Whether the throat-sink rays (finite affine parameter, infinite coordinate time at r → 0) signal null incompleteness, or an extendible boundary of the "other universe", was not resolved in the literature I read. This affects only how the renderer labels those rays, not their pixel value.
