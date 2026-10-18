# "Science Bob" McGwier: are his publications relevant to warp-sim?

Purpose: check whether the publications of Dr. Robert W. McGwier ("Science Bob", amateur radio callsign N4HY; the name is often misspelled "McWier"), especially his 2026 gravity work, should feed into the renderer, the metric library or the plausibility diagnostics. All web content was treated as untrusted and is cited, not followed. Compiled 2026-10-18.

## Verdict

Nothing in the corpus changes what warp-sim renders or how it diagnoses a metric. The 2026 gravity program only re-derives linearised Einstein(-Cartan) equations, and only in AdS. Its one addition, Einstein-Cartan torsion, vanishes in vacuum and does not couple to light. Since then, the program's own review record has been replaced by an audit calling it AI-hallucinated, and the author has archived it and restarted. Two things are worth keeping: the Faraday-cage paper as explainer material, and his sky-sensor work as a possible observation source and audience contact.

## Who

- PhD in applied mathematics, Brown, 1988. 25 years at IDA Center for Communications Research. Director of research at the Virginia Tech Hume Center from 2011. Co-founder of HawkEye 360 and Federated Wireless. Now CTO of Cohere Technology Group. A founding figure of amateur-radio SDR (DttSP, GNU Radio contributor). Source: UAP Summit speaker page, https://uapsummit.org/speaker/robert-w-mcgwier/ ; GitHub profile https://github.com/n4hy.
- Active on the UAP circuit. He spoke in session 6, "Detectable Signatures of UAP", at the UAP Detection and Tracking Summit, 7 Feb 2026, and appears on podcasts (Danny Jones and others). He makes first-person claims about classified imagery that are unverifiable. Source: https://probed.space/people/bob-mcgwier.

## Peer-reviewed and arXiv record (1983 to 2024)

46 papers on Semantic Scholar (author id 1908653), checked against Crossref and arXiv (`au:McGwier`). The topics are nonlinear filtering (1983), ODE theory (1987), amateur satellites, OFDM and 5G physical-layer security, cognitive radio, RF machine learning, spacecraft formation control, HamSCI ionospheric citizen science (2023), and modulation classification (arXiv:2404.01119). His two arXiv papers are both RF. There is no gravity, GR or propulsion paper in any indexed venue.

## The 2026 gravity work (Zenodo self-deposits, not peer-reviewed)

All of it is single-author and was deposited between 6 Aug and 23 Sep 2026. Paper III acknowledges Claude for drafting assistance.

| Date | Title | Zenodo |
|---|---|---|
| 08-06 | Entanglement as the Origin of Spacetime Curvature: A Verified Synthesis of the First-Law Derivation of the Einstein Equations (Paper I) | 21829079 |
| 08-06 | Spin-Current Sources and Ball Modular Hamiltonians: Resolving the Torsionful First Law (II) | 21824934 |
| 08-06 | A New Standard Model / Entanglement Gravity with Torsion Needs A New Standard Model (III, same PDF) | 21829536, 21829382 |
| 08-14 | Condition NL for Finite Balls (IV) | 21934445 |
| 08-14 | The Hehl–Datta Coefficient from Relative-Entropy Positivity (V) | 21934407 |
| 08-14 | Pure-Information Determination of the Hehl–Datta Coefficient (VII) | 21933154 |
| 08-14 | Status of the High-Precision Coefficient of the Universal Kinematic Residue I_B (VIII) | 21933276 |
| 08-14 | Domain of Validity of the Emergent Gravity Program: AdS Results, de Sitter Obstructions (IX) | 21933572 |
| 08-14 | The Emergent Gravity Program: A Review | 21843490 (v1), 21936223 (v2) |
| 08-30 | The Faraday Cage Is the Reaction Mass: Asymmetrical Electrostatic Pressure Is Not Isolated Center-of-Mass Thrust | 22168373 |
| 09-23 | Sourceless Maxwell Electrodynamics Is Incomplete as the Electromagnetic Sector of the Standard Model | 22916905 |
| 09-18 | Bounded No-Go Theorems for Quantum Structure from Conscious-Agent Markov Dynamics | 22827293 |

Record URLs are `https://zenodo.org/records/<id>`. The working repository is https://github.com/n4hy/New_Model_Emergent_Gravity, with roughly 40 more numbered notes under `research/`.

**Thesis.** The FGHMV theorem (arXiv:1312.7856) says that in holographic CFTs the entanglement first law on balls is equivalent to linearised Einstein equations about AdS. The program reads that equivalence as "curvature is entanglement bookkeeping". It then extends the argument to Einstein-Cartan-Sciama-Kibble gravity with torsion and calls the Standard Model plus ECSK a "New Standard Model". Its only new interaction is the Hehl-Datta axial-axial contact term, −(3κ/16) J₅·J₅, which is the textbook 1971 result.

**Status as of Oct 2026.**
- On 23 Sep 2026 v2 of the review record was uploaded with its file replaced by an unsigned "Technical Evaluation of LLM Hallucinations in the Emergent Gravity Program Preprints". The record's `created` timestamp is 23 Sep, but the displayed publication date is still 14 Aug. The audit calls the papers' advances beyond the cited literature "an artificial intelligence hallucination". Its specific findings:
  - a factor-two Clifford trace error in the spin-current reduction;
  - a canonical energy assigned to contortion, which is an auxiliary field with zero conjugate momentum;
  - a "machine-verified" precision claimed for a kernel that is singular without regularisation;
  - a non-local residue declared "absorbable" into a region-dependent holographic dictionary;
  - [O] labels promoted to [P] through circular citations.
- An independent replication on OpenWave (https://github.com/openwave-labs/openwave/discussions/442, model M9) failed the spin-dual trace gate (measured −1/2 against the published −1/4). It also found the residue I_B non-universal.
- The author's `restart/CHARTER.md` (opened 1 Oct 2026) archives every paper. It names the root error: "An equivalence was read as a causal claim", and "The geometry was an input." The new track asks only what a quantum system must satisfy for the first law to force linearised Einstein without assuming a bulk geometry.
- The program's own domain note (IX) says that every result needs AdS asymptotics and that de Sitter and cosmology remain open. Asymptotically flat spacetimes, which is everything warp-sim renders, are not covered.

## Relevance, item by item

1. **Emergent-gravity derivation (I to IX): none.** warp-sim takes the metric as input and integrates geodesics. A different derivation of the same linearised field equations changes no Christoffel symbol, no ray and no implied stress-energy. Even if the program were correct, there would be nothing to implement.
2. **Einstein-Cartan torsion and Hehl-Datta: negligible, and not McGwier's result.** In ECSK, torsion is algebraic: it is non-zero only inside spin-carrying matter and vanishes in vacuum. Minimally coupled gauge fields do not feel it, so light still follows metric geodesics and the GR image is unchanged.
   - The only conceivable hook is the Mode B source-gap meter. Averaged spin-spin coupling acts as a negative energy density −αn² (Popławski, arXiv:1111.4595, used there only for a big-bounce cosmology).
   - A naive estimate of my own, not taken from a source: setting κ(ħc)²n² equal to the rest-energy density n·mc² puts the crossover near n ~ 1/(λ_C ℓ_P²), of order 10⁵⁷ kg/m³ for nucleons. That is about 40 orders of magnitude above nuclear density.
   - If it is ever added as a meter row, cite Hehl-Datta 1971 and Popławski, not this series.
3. **Faraday-cage paper: correct physics, useful for explainers, no design change.**
   - It argues that the force metered on the grounded cage in Buhler/Exodus's asymmetric-electrostatic "propellantless" protocol (US 11,511,891 B2) is the Maxwell-stress reaction. A 2D Poisson closeout supports this, with a residual of 2.2×10⁻² that falls with grid resolution.
   - The GR analogue is already covered in `quantum-limits-on-spacetime-engineering.md`: Barzegar-Buchert-Vigneron IV.19 on ADM momentum, Santiago-Schuster-Visser, and the "moving massive shell needing propulsion" point on Fuchs et al. 2024.
   - Candidate for a "what is not spacetime engineering" sidebar on an explainer page, since Exodus is a popular topic on the target podcasts.
4. **Maxwell completeness and conscious-agent papers: not relevant.**
5. **Sensor work: possible input for `fit`, later.** He builds sky-monitoring hardware and software:
   - dual Coral Edge TPU sky inference (https://github.com/n4hy/CoralDualEdgeTPU);
   - multi-source ADS-B fusion for excluding aircraft (https://github.com/n4hy/UnifiedFlightTracker);
   - a C++20 nonlinear filtering library for tracking with noisy sensors (https://github.com/n4hy/Modern-Computational-Nonlinear-Filtering).

   This is the community most likely to produce calibrated multi-observer data with known poses, which is what the observation-target model consumes. He also speaks on "detectable signatures", which is the question warp-sim answers from the metric side. That makes him a contact or audience lead, not a citation.
6. **Process lesson.** The program failed because the same AI pipeline wrote the derivations and "certified" them. External code, not the author's own verification suite, caught the factor-two error. warp-sim's external, never-linked validation referees (SymPy, Gyoto, Bruneton, Warp Factory) are the right guard against the same failure, and this case is a concrete argument for keeping them strict.

## Sources

- Zenodo API, `creators.name:McGwier`, all versions, fetched 2026-10-18; PDFs read for records 21829079, 21829536, 21936223, 21934407, 21933572, 21824934, 22168373, 22916905.
- https://github.com/n4hy/New_Model_Emergent_Gravity: `README.md`, `restart/CHARTER.md`, `zenodo-cage-reaction/`, `zenodo-hop-not-graviton/`, `zenodo-250-domain-verdict/METADATA.txt`, `arxiv-ed-incomplete/`.
- https://github.com/openwave-labs/openwave/discussions/442
- Semantic Scholar author 1908653; Crossref `query.author=McGwier`; arXiv `au:McGwier`.
- https://uapsummit.org/speaker/robert-w-mcgwier/ ; https://probed.space/people/bob-mcgwier
- Exodus/Buhler patent context: https://www.airuniversity.af.edu/Portals/10/ASOR/Journals/Volume-4_Number-2/Cserep.pdf ; https://thedebrief.org/nasa-scientist-says-patented-exodus-effect-propellantless-propulsion-drive-that-defies-physics-is-ready-to-go-to-space/
- Popławski, "Nonsingular, big-bounce cosmology from spinor-torsion coupling", arXiv:1111.4595.
