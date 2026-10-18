# Knuth, Powell & Reali (2019), "Estimating Flight Characteristics of Anomalous Unidentified Aerial Vehicles", Entropy 21(10):939: cases, numbers, provenance, critiques, and warp-sim observation targets

Reading notes. The paper was read in full from the Europe PMC full-text XML of PMC7514271 (open access, CC BY). Its HTML and XML carry no page numbers, and the MDPI PDF could not be downloaded (bot-blocked), so locations are given by section, equation, figure and table. These are stable across the MDPI, PMC and preprint versions. The SCU Nimitz report was read in full from its 270-page PDF. Its locations are PDF page numbers ("PDF p."), not the printed page numbers. Arithmetic marked "my calculation" is mine, not the authors'.

Bibliographic core: Kevin H. Knuth (Physics, University at Albany SUNY; SCU), Robert M. Powell (SCU), Peter A. Reali (SCU). Received 21 Aug 2019, accepted 21 Sep 2019, published 25 Sep 2019, in the MaxEnt 2019 special issue with three anonymous reviewers. Preprint: preprints.org 201908.0233.v1. No conflict of interest declared, no external funding. — [PMC7514271 full text](https://pmc.ncbi.nlm.nih.gov/articles/PMC7514271/); [MDPI](https://www.mdpi.com/1099-4300/21/10/939); [Crossref record, preprint relation](https://api.crossref.org/works/10.3390/e21100939)

## 1. Which cases does the paper analyse, and what are the input observations for each?

### Takeaway
The paper analyses three encounters: Bethune 1951, JAL 1628 in 1986, and Nimitz 2004. Nimitz is split into three independent estimates: Kevin Day's radar account, Fravor's visual account, and the ATFLIR "FLIR1" video. Aguadilla 2013 is not analysed in this paper. Every Nimitz input except the video comes from witness recollection, passed on through the SCU report or through personal communication with Day. No radar data were available to the authors.

### Cited Findings

**Case selection and stance**
- Cases were chosen from encounters with "multiple professional witnesses observing the UAV in multiple modalities (including sight, radar, infrared imaging, etc.)" and enough information to estimate kinematics. The paper states: "it is assumed that the relevant details of the events were not fabricated or embellished." Uncertainties are "rather liberal … modeled by a Gaussian distribution", and in some cases they marginalise over σ (Section 2, intro). — [Knuth et al. 2019, Sec. 2](https://pmc.ncbi.nlm.nih.gov/articles/PMC7514271/)
- Table 2 ("Summary of Considered Cases") lists only Bethune 1951, JAL1628 1986, and Nimitz 2004 (Day, Fravor, ATFLIR). Aguadilla 2013 does not appear anywhere in the paper. — [Knuth et al. 2019, Table 2](https://pmc.ncbi.nlm.nih.gov/articles/PMC7514271/)
- Knuth's later slides do use Aguadilla, for trans-medium travel: "The Aguadilla UAP enters the water at a speed of just over 100 mph, and continues traveling through the water at about 85 mph." The figures are taken from SCU's separate Aguadilla report. — [Knuth, Szydagis & Mason, "The Flight Characteristics and Physics of UAP" slides](https://www.altpropulsion.com/wp-content/uploads/2021/08/Kevin-Knuth-UAP-Flight-Characteristics.pdf)

**Table 2 of the paper, transcribed** (detection modalities: Vps = visual by multiple pilots, Vpa/s = passenger visual, R = radar, IR = infrared video) — [Knuth et al. 2019, Table 2](https://pmc.ncbi.nlm.nih.gov/articles/PMC7514271/)

| Case | Year | Modalities | Refs | Kinematic model | Figure | Min. acceleration |
|---|---|---|---|---|---|---|
| Bethune | 1951 | Vps, Vpas, R | [14,15] | Eq. (3) | Fig. 1D | 1700 g |
| JAL1628 | 1986 | Vps, R | [21] | Eq. (3) | Fig. 2 | 68 ± 7 g |
| JAL1628 | 1986 | Vps, R | [21] | Eq. (9) | Fig. 2 | 84 ± 8 g |
| Nimitz: Day | 2004 | Vps, R | [22] | Eq. (3) | Fig. 3B | 5370 (−820/+1430) g |
| Nimitz: Fravor | 2004 | Vps, R | [22] | Eq. (17) | "Fig. 4C" (the acceleration histogram is actually Fig. 4D) | 150 (−80/+140) g |
| Nimitz: ATFLIR | 2004 | Vps, R, IR | [22] | Eq. (23) | Fig. 6D | 75.9 ± 0.2 g |

**Bethune, 21 Feb 1951 (Section 2.1)** — [Knuth et al. 2019, Sec. 2.1](https://pmc.ncbi.nlm.nih.gov/articles/PMC7514271/)
- Navy R5D, Keflavik to Argentia. Flying on autopilot at 10,000 ft, ground speed "over 200 knots", on a clear night.
- First seen as a yellow glow 30–35 miles away. Lights at 5–7 miles, about 30° to the right, went out and a halo appeared on the water.
- The object rose to "about 100 to 200 feet below their altitude in a fraction of a second" and about 200–300 ft in front of the aircraft. It was a metallic disc of 200–300 ft diameter, flew alongside for about 5 min, and left at "in excess of 1500 mph", which Gander radar later put at "about 1800 mph".
- Input discrepancy noted by the authors: the start distance is 5–7 miles in Bethune's NICAP letter but 15 miles in his Sirius Disclosure interview. The paper re-analysed with 5–7 miles "to ensure a more conservative lower bound".
- Monte Carlo inputs: duration t is a truncated Gaussian, 1 s ± 1 s. Altitude h is a truncated Gaussian, 9800 ± 200 ft, cut at 10,000 ft. Depression angle 17.52° (Eq. 1: arctan(10,000 ft / 31,680 ft), with d = 6 mi) ± 5°, the "angular width of one's fist".

**JAL 1628, 17 Nov 1986 (Section 2.3)** — [Knuth et al. 2019, Sec. 2.3](https://pmc.ncbi.nlm.nih.gov/articles/PMC7514271/)
- A large round object "about the size of an aircraft carrier (four Boeing 747s in diameter)" followed the flight for about 31 min. It was tracked on FAA AN/FPS-117 radar (range 5–250 nmi, range precision < 50 m).
- On radar it stayed about 7.5 mi from the airliner and changed sides "within one 12 s radar sweep". The paper notes that FAA's Callahan said 10 s, but the radar data show 12 s.
- Inputs: t = 12 s exactly. Radius 7.50 ± 0.75 mi; the 10 % uncertainty is "almost four times greater than the FAA Long-Range Radar precision of 0.2 mi".

**Nimitz, 14 Nov 2004 (Section 2.4)** — [Knuth et al. 2019, Sec. 2.4](https://pmc.ncbi.nlm.nih.gov/articles/PMC7514271/)
- Data sources named by the paper: eyewitness information from pilots and radar operators, "FOIA releases of four Navy documents", and a DIA-released IR video taken by an F/A-18F with an AN/ASQ-228 ATFLIR. The descriptions "were summarized from the more detailed study published by the Scientific Coalition for UAP Studies (SCU) [22]".
- Day (Section 2.4.1, radar on USS Princeton, SPY-1):
  - Days earlier, UAPs appeared at "80,000+ feet" north of CSG 11 near Santa Catalina and San Clemente Islands. Day "informed us" that the BMD radar had detected them in low Earth orbit first; the source is Day, personal communication, 2019, ref. [23].
  - They came in groups of 10–20, dropped to 28,000 ft "with a several hundred foot variation", and tracked south at about 100 knots.
  - "Periodically, the UAPs would drop from 28,000 feet to sea level (estimated to be 50 feet), or under the surface, in 0.78 s."
  - Inputs: Δy = 8530 ± 90 m (−28,000 ft ± 295 ft; σ from the 200–300 ft altitude spread between objects). t′ = 0.78 ± 0.08 s ("conservative 10 % uncertainty").
- Fravor and Slaight (Section 2.4.2):
  - Intercept vector to a contact "at a distance of 60 miles and an altitude of 20,000 feet". At "merge plot" they saw a disturbed patch of water, apparently a large object "submerged 10 to 15 feet below the surface".
  - All four aircrew saw a white Tic-Tac shape "moving erratically back and forth … making instantaneous changes in direction without changing speed". Its size was put at that of an F-18, "about 56 feet in length and 10–15 feet wide", with "no apparent effect on the ocean surface as one would expect from something like rotor wash from a helicopter".
  - It rose to meet Fravor, they circled, it "accelerated … across Fravor's nose heading south" and "was gone within a second". For comparison, a Mach 3 jet "takes 10 to 15 s to disappear from sight". Slaight: "shot out of a rifle".
  - The engagement lasted 5 min. Afterwards the Princeton reported the object at the pre-set CAP point, about R = 60 mi away. Eq. 16 gives the chance of hitting that spot at random, at 1 mi resolution, as 1/(πR²) = 1/11310 = 0.0088 %. The paper adds that the object "was not observed on radar moving to the CAP point" and that "it is not clear that it was the specific UAV that CDR Fravor encountered".
  - Analysis inputs: length 40 ft, width w = 10 ft. Visual acuity is a truncated Gaussian of 1/30° ± 1/60°, cut at 1/60°. Duration 1 ± 1 s, truncated to positive values.
- ATFLIR (Section 2.4.3):
  - A later F/A-18F guided by an E-2 picked up a contact "33 miles to the south" on RWS (range-while-search) radar. The analysed segment is the last 32 frames of the "Nimitz video" at 29.97 frames/s.
  - From 0.267 s (8 frames) before the segment to its end, "the aircraft orientation was fixed and the ATFLIR orientation was fixed at a zenith angle of 5° above the aircraft axis and at an azimuthal angle of 8° left of the aircraft axis, so that the apparent motion of the UAV in the video frames is attributable only to the physical motion of the UAV".
  - Field of view: about 606 pixels span 0.7° in NAR mode. Zoom changes from 1 to 2 (0.35°) at frame 16, which shows as a discontinuity. Size assumption: 40 ft, "probably an underestimate". Orientation φ is a uniform unknown, which "allowed one to at least put an upper bound on the range z₀".
  - The position of the right edge in each frame is the centre plus one σ of a half-Gaussian fitted, with a Student-t likelihood, to the brightest pixel row (Fig. 5B).

**SCU primary report behind the Nimitz case** (Powell, Reali, Thompson, Beall, Kimzey, Cates, Hoffman, "A Forensic Analysis of Navy Carrier Strike Group Eleven's Encounter with an Anomalous Aerial Vehicle". 270 pp; PDF created Feb 2019, modified Aug 2019; web post dated 3 Mar 2019, updated 13 Nov 2024) — [SCU post](https://www.explorescu.org/post/nimitz_strike_group_2004); [SCU PDF](https://1ad59488-e74b-484c-a673-93655740754d.usrfiles.com/ugd/1ad594_bdf33403d1044939845a00a5bbf6d844.pdf)
- Abstract (PDF p.3):
  - "Calculated AAV accelerations ranged from 40 g-forces to hundreds of g-forces and estimated power based on a weight of one ton ranged from one to nine gigawatts."
  - It contrasts this with 9 g limits for the F-22 and F-35, and F-35 structural integrity to 13.5 g.
- Radar narrative (PDF p.8):
  - AAVs arrived in "waves of 8-20" and were "first noticed over the Catalina Islands and traveled south at 80,000+ feet at about 100 knots". The Princeton FC and CEC personnel recalibrated and found no errors. The Nimitz and an E-2 (AN/APS-145) also detected them.
  - On 14 Nov "14 AAVs" were "spread out uniformly across about 100 miles".
  - "The AAVs, originally at 80,000+ feet, were observed to descend in as little as 0.78 second to various altitudes from 28,000 feet to as low as just 50 feet or less above the ocean surface."
  - Weather: "clear skies, no wind, and very calm water". Nimitz deck log position at 1130: 31°12.3′N 117°52.2′W.
- Kurth (VMFA-232), first on scene (PDF p.9): white-water disturbance "a circular area that was 50-100 meters in size".
- Water disturbance and other contacts (PDF p.10):
  - Fravor estimated a submerged object "about the size of a 737 (about 120 feet in length) roughly 10-15 feet under the surface".
  - Voorhis said an underwater object "was tracked at 500 knots"; this was never confirmed.
  - "Merge plot" separation: Day said only "some value less than a mile"; SCU suspects ½ mile.
- Visual geometry (PDF p.10–11):
  - The Tic Tac was "50 feet above the water". Fravor's quote: "about 3,000 feet below us and about a mile across the circle. It's about the size of an F-18. So you know 47 feet long."
  - Fravor descended to about 12,000–16,000 ft; the wingman stayed at 20,000 ft.
- Departure (PDF p.12–13): "The 'Tic-Tac' shoots up across Fravor's nose and instantaneously heads south at an inclined angle." Then "The 'Tic-Tac' has traveled 60 NM in a couple of minutes or less."
- Slaight (PDF p.13–14):
  - "40 to 50 feet long, 10 to 15 feet wide, off-white … no audible noise or sound".
  - "defined edges", but "a 'fuzzy or wavy looking border around the entire surfaces of the object' … 'it looked like what the heat waves would look like coming off a hot paved road'".
  - "It was there….then it rifled off, out of sight in a split second … no gradual acceleration or spooling up period."
- Princeton CIC (PDF p.14–15):
  - At the intercept, "the other 14 radar targets … began to drop from altitude towards the ocean".
  - Voorhis: "spot radar sightings … moving faster than our radar could register".
  - Afterwards the targets "ascended and returned to their original altitudes of 80,000+ feet in less than a second and began to track together to the south at 100 knots".
- Missing data (PDF p.16–17): RWS contact at about 33 miles; STT lock attempts failed; jamming is disputed (Fravor yes, the Executive Summary "no jamming cues"). Day found the communication logs erased. Voorhis handed CEC magnetic tapes to non-uniformed personnel within about 12 h and erased the backups. Voorhis: "you could pretty much recreate the entire event with the CEC data."
- FOIA document reproduced in the SCU report (PDF p.98), Navy event narrative:
  - "LARGE UNID OBJECT IN WATER AT 1430L … STEAM/SMOKE/CHURNING … MUCH LARGER THAN A SUBMARINE".
  - "CAPSULE SHAPED (WINGLESS, MOBILE, WHITE, OBLONG PILL SHAPED, 25-30 FEET IN LENGTH, NO VISIBLE MARKINGS AND NO GLASS) 5NM WEST FROM POSITION OF UNID OBJECT IN WATER. CAPSULE (ALT 4K FT AT COURSE 300) PASSED UNDER FAST EAGLE 110 (ALT 16KFT) … CAPSULE BEGAN CLIMBING AND TURNED INSIDE OF FAST EAGLE'S TURN RADIUS. PILOT ESTIMATED THAT CAPSULE ACHIEVED 600-700 KTS … 110 LOST VISUAL ID OF CAPSULE IN HAZE. LAST VISUAL CONTACT HAD CAPSULE AT 14KFT HEADING DUE EAST … CPA OF ACFT 110 FROM CONTACT 4000-5000 FT."
- Debrief account reproduced in the SCU appendices (PDF p.106): "about 46 feet long (roughly fighter-sized) … no visible windows, nacelles, wings or propulsion systems".

**Fravor's sworn written statement, 26 Jul 2023** — [Fravor, House Oversight statement](https://oversight.house.gov/wp-content/uploads/2023/07/David-Fravor-Statement-for-House-Oversight-Committee.pdf)
- The CAP point was "roughly 40 miles South of the ship". The Aegis operators had seen objects for 2 weeks "descending from above 80,000ft and coming rapidly down to 20,000ft would stay for hours and then go straight back up".
- At merge plot, at 20,000 ft, they saw white water and "a small white Tic Tac shaped object with the longitudinal axis pointing N/S … No Rotors, No Rotor wash".
- Final geometry: "Our altitude at this point was approximately 15,000ft with the Tic Tac at about 12,000ft. As we pulled nose onto the object at approximately ½ of a mile … it rapidly accelerated and disappeared right in front of our aircraft. Our wingman, roughly 8,000ft above us, also lost visual."
- "As we turned back towards our CAP point, roughly 60 miles east … This Tic Tac Object had just traveled 60 miles in a very short period of time (less than a minute)." He also says the targeting-pod video shows no IR plume.

### Inferences
- The Nimitz inputs fall into three provenance tiers. (a) The ATFLIR video is a recorded instrument output, though without range, pod telemetry or calibration. (b) The pilots' accounts are recorded in a 2004-era Navy narrative and in later interviews and sworn statements. (c) Day's radar numbers are one person's recollection or notes, which reached the paper by personal communication, with no released track data.
- The paper's three Nimitz estimates are not independent of SCU. All descriptions are "summarized from" SCU [22], and Powell and Reali are SCU authors.
- Fravor's sworn 2023 geometry (object at about 12,000 ft, about ½ mile ahead, observer at about 15,000 ft, wingman about 8,000 ft higher) is more specific than the geometry the paper used. It is the better basis for a scene pose.

### Gaps
- No SPY-1, CEC or E-2 track data, and no ATFLIR pod telemetry (range, pod angles per frame), are public. The paper's authors did not have them either.
- The four FOIA documents the paper uses are only partly reproduced in SCU. The provenance of the "Executive Summary" has been questioned: the Black Vault show notes say it was "not officially confirmed as genuine".
- MDPI PDF page numbers were not obtained.

## 2. What are the derived numbers, how are they derived, which are lower bounds, and what does the paper say about sonic booms, heat and air disturbance?

### Takeaway
Every acceleration comes from a minimum-peak-acceleration kinematic profile applied to witness-derived distances and times, propagated through broad, often truncated Gaussian priors. The profiles are: constant acceleration to the midpoint then equal deceleration, constant acceleration from rest, or centripetal-only. The headline is 5370 g (mode) for Day's 28,000 ft drop in 0.78 s. With an assumed 1000 kg mass and conventional propulsion, that gives about 46,000 mph, 1100 GW peak power and at least 4.3 × 10¹¹ J. The paper asserts, generically and without case-specific sourcing, that no sonic booms, heat or air disturbance accompanied any of this.

### Cited Findings

**Kinematic models and statistics** — [Knuth et al. 2019, Secs. 2.1–2.4, Eqs. 2–3, 7–9, 10–15, 17–23](https://pmc.ncbi.nlm.nih.gov/articles/PMC7514271/)
- Midpoint model (Eqs. 2–3): ½r = ½a(t/2)², so r = ¼at², giving a = 4r/t². This is "a lower bound on the acceleration … obtained by assuming that the UAV accelerated at a constant rate for one half of the distance and then decelerated at the same rate". Gravity is ignored, and the observing aircraft is treated as at rest. At 200 knots the R5D moves 338 ft in 1 s.
- Section 2.2 warns that the modes and means of the input densities do not map through Eq. 3, because p(y) = p(x)|df/dx|⁻¹ (Eqs. 4–6). Accelerations are therefore computed sample by sample, and modes and means of the output distribution are reported.
- **Bethune**: the most probable acceleration is "approximately 10^3.23 ≈ 1700 g" (Fig. 1D; Sec. 2.1, "at least on the order of").
- **JAL 1628, linear model**: the object crosses the circle's diameter in 12 s under the midpoint model, giving **68 ± 7 g** (Fig. 2B).
- **JAL 1628, circular model**: a 180° arc at constant speed, v = πr/t (Eq. 8), centripetal only, a = π²r/t² (Eq. 9). This "provides a reasonable lower bound", giving **84 ± 8 g** (Fig. 2C).
- **Day, maximum-likelihood route**:
  - The joint Gaussian likelihood in y and t, marginalised over t, is P(y|a,I) = (2πσ_yσ_t)⁻¹ ∫ exp[−(y + ¼at²)²/(2σ_y²) − (t − t′)²/(2σ_t²)] dt (Eqs. 10–13). The integrand, "the exponential of a quartic polynomial in t", was solved numerically.
  - With a uniform prior on a, the posterior is proportional to the likelihood (Eq. 14). This gives **a = 5600 (−1190/+2270) g** (Fig. 3A).
- **Day, sampling route**: **most probable 5370 (−820/+1430) g, mean 5950 g** (Fig. 3B). Table 2 uses the 5370 g value.
- **Day, speed**: "Since we want a minimal power estimate, we took the acceleration as 5370 g and assumed that the UAP had a mass of 1000 kg". The comparison mass for an F/A-18 is "32000 lbs, corresponding to 14550 kg". Peak speed is "about 46000 mph during the descent, or 60 times the speed of sound" (Sec. 2.4.1).
- **Day, power**: P = Fv = mav = ma²t (Eq. 15), "assuming that the UAV is propelled in a conventional way". "The required power peaks at a shocking 1100 GW", more than 10 times total US nuclear output; for comparison, Palo Verde is about 3.3 GW (Fig. 3C).
- **Day, energy**: "the Tic-Tac UAV dropping from 28,000 ft to sea level in 0.78 s involved at least 4.3 × 10¹¹ J of energy (assuming a mass of 1000 kg), which is equivalent to about 100 tons of TNT, or the yield of 200 Tomahawk cruise missiles, released in ¾ of a second" (Sec. 3; the PMC XML renders "¾" as "34").
- **Fravor**:
  - Constant acceleration from rest, d = ½at² (Eq. 17). The disappearance distance is set by acuity: d = w/(2 tan(θ/2)) (Eq. 18). With w = 10 ft and θ = 1/60°, d ≈ 6.5 mi. The acuity-derived distance distribution "peaks around 2.25 mi" (Fig. 4B).
  - Result: **most probable 150 (−80/+140) g, mean about 550 g** (Fig. 4D).
  - "Please note that this is a lower bound, probably far below the observed acceleration if the UAV accelerated briefly as if 'shot out of a rifle' and then traveled at a constant speed."
- **ATFLIR**:
  - Four kinematic models fitted by nested sampling (N = 500, run until ΔlogZ < 10⁻⁵), with uniform priors and a Student-t likelihood (Eqs. 20–23).
  - Model 1: constant aₓ. Model 2: constant aₓ and a_z. Model 3: aₓ until frame 16, then constant velocity. Model 4: aₓ and a_z until frame 16, then constant velocity.
  - Pixel scale: X_scale = (FOV_pix/2) / (z₀ tan(0.7°/2)) (Eq. 19).
  - Model 4 wins "by a factor of exp(1200)", with **aₓ = −35.64 ± 0.08 g, a_z = 67.04 ± 0.18 g, overall 75.9 ± 0.2 g "for about 0.53 s to the left and away from the observer"**.
  - "the residuals indicate that a more precise model would consist of multiple episodes of acceleration and deceleration … This was observed in SCU's analysis [22] where the accelerations were estimated to vary from around 40 to 80 g" (Sec. 2.4.3; Fig. 6; Table 1).

**Table 1 of the paper, transcribed** ("Kinematic Models for Nimitz Video"; uncertainties in logZ "on the order of one or less", not listed) — [Knuth et al. 2019, Table 1](https://pmc.ncbi.nlm.nih.gov/articles/PMC7514271/)

| Model | logZ | logL | aₓ (g) | a_z (g) | x₀ (m) | z₀ (m) |
|---|---|---|---|---|---|---|
| 1 | −253,640 | −253,614 | −71.1 ± 0.7 | – | −15.40 ± 0.04 | 119,700 ± 1200 |
| 2 | −236,950 | −236,287 | 7.564 ± 0.002 | 99.994 ± 0.005 | −13.36 ± 0.04 | 12,193 ± 1 |
| 3 | −53,282 | −53,261 | −40.2 ± 3.8 | – | −4.02 ± 0.05 | 49,700 ± 4800 |
| **4** | **−52,084** | **−52,031** | **−35.64 ± 0.08** | **67.04 ± 0.18** | **−3.89 ± 0.05** | **43,870 ± 110** |

**Context numbers in the Discussion (Section 3) and the interstellar argument** — [Knuth et al. 2019, Sec. 3, Table 3, Fig. 7, Eqs. 24–26](https://pmc.ncbi.nlm.nih.gov/articles/PMC7514271/)
- "The observed UAV accelerations range from about 70 g to well over 5000 g". The abstract says "almost 100 g to 1000s of gs", and Sec. 2 says "100 g to well over 5000 g". Comparisons:
  - Minot AFB 1968 radar: 175–4407 m/s² (17.9–450 g) [Poher, ref. 28].
  - Oberth 1954: top measured speed 19 km/s ("Mach 55"), "comparable to the maximum speed of ∼Mach 60 we estimated".
  - Human tolerance (Eiband): 45 g for 0.044 s, falling to 25 g for durations over 0.2 s.
  - F-35 structural integrity 13.5 g. Crotale NG VT1 airframe 50 g, maneuvering 35 g.
- Relativistic rocket with mid-trip turnaround:
  - Ship time τ = (2c/a) acosh(ad/(2c²) + 1) (Eq. 24). Galactic-frame time t = 2√(d²/(2c)² + d/a) (Eq. 25), which "is always slightly longer than it would be if one were traveling at the speed of light". Speed v = c tanh(aτ/c) = at/√((at/c)² + 1) (Eq. 26).
  - My check of Eq. 25 against Table 3: 1000 g and d = 4.37 ly give t = 4.372 y, which matches.
  - At 1000 g a craft reaches 10 % c in just under 1 h, 30 % c in under 3 h, and > 90 % c in under 24 h (Fig. 7A).
  - At 100 g: 10 % c in 8.5 h, Proxima in about 1.5 months ship time (Fig. 7B).
- Table 3 values: at 100 g, Proxima (4.37 ly) τ = 43.3 d, t = 4.389 y. At 1000 g, τ = 6.0 d, t = 4.372 y. At 5000 g, τ = 1.4 d, t = 4.370 y. Tau Ceti 11.9 ly at 1000 g: τ = 6.7 d. TRAPPIST-1 39.17 ly at 5000 g: τ = 1.73 d, t = 39.000 y.

**Lower-bound status as stated by the authors**
- Abstract: "estimate lower bounds on the accelerations". Discussion: "The analyses we performed aimed to estimate lower bounds on the acceleration. This was found by assuming that the UAVs accelerated a constant rate."
- Fravor: explicitly a lower bound. JAL centripetal: "a reasonable lower bound". ATFLIR: a best-fit model estimate, "expected to be underestimated" because 40 ft is "probably an underestimate". Power: "minimal" because of the 1000 kg mass. Energy: "at least". — [Knuth et al. 2019, Abstract, Secs. 2.3, 2.4.1–2.4.3, 3](https://pmc.ncbi.nlm.nih.gov/articles/PMC7514271/)

**What the paper says about sonic booms, heat and air disturbance**
- Abstract: "no observed air disturbance, no sonic booms, and no evidence of excessive heat commensurate with even the minimal estimated energies". Introduction: craft "operate in multiple media … without apparent hindrance, sonic booms, or heat dumps [4]". Ref. 4 is Elizondo's 2019 conference talk.
- Discussion: "do not produce sonic booms or excessive heat that would be released given the hundreds of GigaWatts of power … One would have expected a catastrophic effect on the surrounding environment."
- The only case-specific air or water statement is in Sec. 2.4.2: "its movement had no apparent effect on the ocean surface as one would expect from something like rotor wash". — [Knuth et al. 2019](https://pmc.ncbi.nlm.nih.gov/articles/PMC7514271/)
- The closest SCU witness statement is Slaight: "no audible noise or sound" (PDF p.13). — [SCU PDF](https://1ad59488-e74b-484c-a673-93655740754d.usrfiles.com/ugd/1ad594_bdf33403d1044939845a00a5bbf6d844.pdf)

**SCU's own numbers for the same events, which differ from the paper's** — [SCU PDF](https://1ad59488-e74b-484c-a673-93655740754d.usrfiles.com/ugd/1ad594_bdf33403d1044939845a00a5bbf6d844.pdf)
- Sec. 3.1 (PDF p.18) and Appendix G (PDF p.169–170): "the object moved from 80,000+ feet to 20,000 feet in 0.78 second". That is 60,000 ft (18.3 km) with zero initial and final velocity. The linear-velocity profile gives "104,895 mph … 12,250 g-forces" and 5126.5 GW at an 18-ton F/A-18 mass; the summary text says "90 gigawatts". The parabolic profile gives 78,409 mph and 18,385 g. A 6 s variant gives 207 g and 11.3 GW.
  - Appendix G states: "The time of 0.78 seconds is based on the Senior Chief's notes of the time measured for the AAV to move from 80,000 ft to 20,000 ft."
- Sec. 3.2 (PDF p.18) and Appendix I (PDF p.181–193), visual "Blind Point Distance":
  - A 60 ft object at 1 arcmin is lost at 39.1 mi, giving 281,520 mph and 12,823 g for a 1 s disappearance.
  - A 15 ft object at 9.8 mi with a 2 s disappearance gives 35,280 mph and 803 g.
  - Appendix I's power range at maximum velocity: "a minimum of 441 megawatts and a maximum of 2,670,000 gigawatts". It notes that exploding the TNT-equivalent "would be quite noticeable in the atmosphere and cause massive sonic and shock wave disturbances" (PDF p.193).
- Appendix J (PDF p.203–213), FLIR1 average accelerations:
  - 20.58–52.54 g for target distances of 93,000–173,000 ft (17.6–32.8 mi). Table 4 overall averages are 24.85–47.68 g.
  - If the object were an F/A-18, it would have to be 17–22 miles away (PDF p.19).
- Appendix K (PDF p.229–236), the "Rifle Shot Acceleration":
  - Frames 2155–2157, a path of "approximately 91.55 pixels" over 3 frames (66.7 ms) straddling the zoom-1 to zoom-2 transition.
  - "Conservatively, the acceleration estimates were between 2,270 and 4,540 g-forces" for a 30–60 ft target.
  - The appendix itself flags as issues that "the accelerations were attributable to artifacts created by the zoom change" and that "it is not proven that the displacements … were indeed accelerations of the target".

### Inferences
- Arithmetic check of Day's case (my calculation, g = 9.80665 m/s²):
  - Mean values in Eq. 3 give 4·8530/0.78² = 56,082 m/s² ≈ 5719 g.
  - At a = 5370 g = 52,662 m/s², v_max = a·t/2 = 20,538 m/s = 45,942 mph, which matches "46000 mph". The paper's "Mach 60" uses about 343 m/s; at the 4–8.5 km altitudes involved it is closer to Mach 61–67.
  - Peak P = m·a·v_max = 1.08 × 10¹² W, which matches 1100 GW.
  - The paper's 4.3 × 10¹¹ J equals m·v_max² = 4.2 × 10¹¹ J. That is the kinetic energy put in on acceleration plus the same amount removed on deceleration, both counted, not ½mv². The potential-energy change m·g·Δh = 8.4 × 10⁷ J is negligible.
  - With the F/A-18-like 14,550 kg the paper mentions, all energies and powers scale by 14.55: about 6.1 × 10¹² J and about 16 TW peak.
- Using SCU's 60,000 ft endpoints instead (my calculation) gives a = 12,261 g and v_max = 46.9 km/s. So the choice of endpoints alone changes the headline by a factor of 2.3.
- "Lower bound" means "lower bound given the kinematic model and the input distance and time". It is not a statistical lower bound. The reported values are modes or means of broad distributions; Fravor's mode 150 g has a −80 g interval, so the distribution extends to about 70 g. The bound is only as good as the distance and time inputs. For Fravor, the distance is the assumed range at which the object became invisible, which is inferred from acuity, not observed.
- The power and energy figures are conditional, as the paper says, on "the UAV … propelled in a conventional way" (reaction or kinetic). Under a free-fall or spacetime-geometry hypothesis, the hull's proper acceleration and its work done against inertia are not the relevant cost. That is why these numbers belong in warp-sim as zero-weight reference diagnostics (Section 4).
- An air-drag check the paper does not make (my calculation with the Loeb–Kirkpatrick bow-shock formula, P ≈ ½Aρv³):
  - For the Day descent at v_max = 20.5 km/s around the midpoint (about 4.3 km altitude, ρ ≈ 0.78 kg/m³), an end-on 3.05 m-diameter hull (A = 7.3 m²) dissipates about 2.5 × 10¹³ W. With the 10 % optical fraction that is an optical luminosity of about 2.5 × 10¹² W.
  - Broadside (12.2 m × 3.05 m, 37 m²) gives about 1.3 × 10¹⁴ W.
  - So the "no heat or fireball" absence is more constraining than the paper's 1.1 TW kinetic figure suggests: 20 to 100 times larger, independent of mass.
- Model 4's motion over its 15 frames (0.50 s at 29.97 fps; the paper says about 0.53 s), my calculation:
  - Δx ≈ 44 m and vₓ ≈ 175 m/s laterally; Δz ≈ 82 m and v_z ≈ 329 m/s radially; |v| ≈ 373 m/s at the end.
  - At z₀ = 43.87 km the lateral displacement is about 0.057°: 8 % of the 0.7° NAR field, or about 49 px at 1×. One pixel at 1× is about 20 µrad, or 0.88 m at z₀.
  - So even the "75.9 g" fit corresponds to a modest, sub-0.1° apparent motion, ending only just supersonic.

### Gaps
- The paper does not publish its per-frame right-edge positions (Fig. 6 data), the prior ranges for the nested-sampling parameters, or the Student-t scale and degrees of freedom. The FLIR1 fit cannot be reproduced from the text alone.
- The XML flattens the equation typesetting. Eqs. 24–26 above were rebuilt from the flattened text and checked numerically against Table 3, not against the typeset PDF.
- No case-specific source is given for "no sonic boom" in any case.

## 3. Data provenance and quality issues, critiques, and later work or responses by the authors

### Takeaway
The weakest link is the 0.78 s descent. Its endpoints differ between the paper (28,000 ft to 50 ft) and SCU's own analysis (80,000+ ft to 20,000 ft), and both rest only on Day's recollection or notes. The radar records have never been released, and in 2025 a former acting AARO director said the Navy and AARO could not find them. The FLIR1 "acceleration" is contested: skeptic analyses (Mick West, Metabunk geometric models) find no acceleration once the 1×-to-2× zoom and the loss of lock are accounted for, and SCU's own appendix flags the zoom artefact.

No published rebuttal of the paper in a journal, no erratum and no author response to critics were found. The authors later repeated the headline numbers, in 2021 slides, a 2023 Progress in Aerospace Sciences paper and the 2025 Progress in Aerospace Sciences review, adding only a generic caveat that "more data are needed … to rule out observational errors".

### Cited Findings

**The 0.78 s claim: provenance and inconsistencies**
- The paper cites Day as personal communication [23] for the LEO and 80,000 ft detections. Its Sec. 2.4.1 inputs are "28,000 feet to sea level (estimated to be 50 feet), or under the surface, in 0.78 s". — [Knuth et al. 2019, Sec. 2.4.1](https://pmc.ncbi.nlm.nih.gov/articles/PMC7514271/)
- SCU Sec. 3.1 and Appendix G instead give "80,000+ feet to 20,000 feet in 0.78 second … based on the Senior Chief's notes". SCU PDF p.8 says "descend in as little as 0.78 second to various altitudes from 28,000 feet to as low as just 50 feet". SCU also notes that the leaked Executive Summary says "60,000 feet and descending to 50 feet in seconds" (PDF p.115). — [SCU PDF](https://1ad59488-e74b-484c-a673-93655740754d.usrfiles.com/ugd/1ad594_bdf33403d1044939845a00a5bbf6d844.pdf)
- Fravor's 2023 statement gives a third version, "descending from above 80,000ft and coming rapidly down to 20,000ft would stay for hours", with no time figure. — [Fravor 2023](https://oversight.house.gov/wp-content/uploads/2023/07/David-Fravor-Statement-for-House-Oversight-Committee.pdf)
- Metabunk forum critique of Day's recollections, from 2021 posts:
  - "we dont have a validated source for the 80k feet". The poster claims Day "never saw them on this altitude himself but heard about it". This is a forum assertion, not a documented quote.
  - Another poster argues the radar software may have created the dive by track extrapolation, a systematic error.
  - Mick West (15 Feb 2021) says Day's track geometry conflicts with the Nimitz deck log ("does not seem possible").
  - West (11 Jun 2021) says the ICBM-radar detection was never "established beyond a story from Kevin Day". — [Metabunk, Kevin Day's recollections thread](https://www.metabunk.org/goto/post?id=251179)
- Phil Metzger, planetary scientist and former NASA radar/avionics engineer, posting on X and quoted on Metabunk, Aug 2023:
  - "the radar observations are my biggest cause for doubt". The radar targets "could have been upper altitude ice crystals with the radar having trouble tracking such a weak target", which "seemed to dive faster than possible toward the ocean repeatedly".
  - The Princeton object at "40-60 km away" was "possibly unrelated", and the FLIR object was "a stationary object, probably a balloon". — [Metabunk, Metzger thread](https://metabunk.org/goto/post?id=296482)

**Missing primary data**
- SCU (PDF p.16–17) records witness testimony that communication logs were erased and CEC tapes were taken. A NORAD reply that it held no radar data is reproduced at PDF p.91. — [SCU PDF](https://1ad59488-e74b-484c-a673-93655740754d.usrfiles.com/ugd/1ad594_bdf33403d1044939845a00a5bbf6d844.pdf)
- Former acting AARO director Tim Phillips, interviewed by Mick West and reported 19 Jun 2025:
  - "the Navy had completed their investigation and shared it with AARO, hasn't gone public yet". Third Fleet "sent people to the Princeton to get recordings", and the data went to Dahlgren.
  - "We could not find that data"; logs "we could not find them, the Navy could not find them". Asked whether the case can be explained: "Not after 20 years." — [Sentinel News](https://www.sentinel-news.org/p/fmr-aaro-dir-tim-philips-on-the-nimitz)
- DoD statement, 27 Apr 2020: DoD authorised release of three Navy videos (Nov 2004; Jan 2015) "which have been circulating in the public domain after unauthorized releases in 2007 and 2017 … The aerial phenomena observed in the videos remain characterized as 'unidentified.'" — [DoD release, archived](https://web.archive.org/web/2020/https://www.defense.gov/Newsroom/Releases/Release/Article/2165713/statement-by-the-department-of-defense-on-the-release-of-historical-navy-videos/)
- A BAASS (AAWSAP-contractor) "Tic_Tac_Full_Report.pdf" (34.3 MB) circulated from 1 Jun 2025. According to Metabunk posters it gives a length of about 46 ft and a visual range of about 1 mile. Posters criticise its radar section as modelling a possible glitch as a physical object, and note a −5° versus 5° elevation error. — [Metabunk, BAASS thread](https://www.metabunk.org/threads/the-baass-nimitz-tic-tac-analysis.14240/)
- Knuth et al. (2025) quote George Knapp: the first case investigated by AAWSAP was the 2004 Nimitz event, and its report "was more than 140 pages long". — [Knuth et al. 2025, arXiv:2502.06794, p.9](https://arxiv.org/abs/2502.06794)

**Witness-report inconsistencies relevant to the inputs**
- Length:
  - 25–30 ft: Navy narrative (SCU PDF p.98).
  - 40–50 ft: Slaight (PDF p.13).
  - 40–60 ft: SCU Sec. 3.2 (PDF p.18).
  - 46 ft: debrief account (PDF p.106).
  - 47 ft: Fravor (PDF p.11).
  - "about 56 feet": the paper's narrative, which then analyses 40 ft. — [SCU PDF](https://1ad59488-e74b-484c-a673-93655740754d.usrfiles.com/ugd/1ad594_bdf33403d1044939845a00a5bbf6d844.pdf); [Knuth et al. 2019, Sec. 2.4.2](https://pmc.ncbi.nlm.nih.gov/articles/PMC7514271/)
- Departure: the paper and SCU say "heading south" and "south at an inclined angle". The Navy narrative says "LOST VISUAL ID OF CAPSULE IN HAZE. LAST VISUAL CONTACT HAD CAPSULE AT 14KFT HEADING DUE EAST" with a 600–700 kt estimate (SCU PDF p.98). SCU's own weather summary says "clear skies" (PDF p.8). — [SCU PDF](https://1ad59488-e74b-484c-a673-93655740754d.usrfiles.com/ugd/1ad594_bdf33403d1044939845a00a5bbf6d844.pdf)
- CAP point:
  - Distance: 40 mi south of the ship and "roughly 60 miles east" of the intercept, per Fravor 2023. The paper uses R = 60 mi; SCU Appendix I uses 40 mi.
  - Time: "less than a minute" (Fravor 2023) versus "a couple of minutes or less" (SCU p.12).
  - The paper itself concedes the object was "not observed on radar moving to the CAP point" and that it may not be the same object. — [Fravor 2023](https://oversight.house.gov/wp-content/uploads/2023/07/David-Fravor-Statement-for-House-Oversight-Committee.pdf); [Knuth et al. 2019, Sec. 2.4.2](https://pmc.ncbi.nlm.nih.gov/articles/PMC7514271/)

**FLIR1 critiques**
- Mick West, Metabunk, 23 Oct 2017:
  - "consistent with a distant (>50 miles away) plane flying away from the camera"; "the camera heading … got from 4°R to 8° L, at which point the tracking seems to fail".
  - "At the end of the video it gently drifts off to the left … A sudden jump between 1x and 2x zoom makes this look vastly more dramatic than it actually is."
  - 22 Dec 2017: after rescaling the 2× section, "there isn't actually any speed up". — [Metabunk FLIR1 thread](https://www.metabunk.org/threads/2004-uss-nimitz-tic-tac-ufo-flir-footage-flir1.9190/)
- TheCholla, Metabunk, 31 Jul 2021: a geometric model from the ATFLIR bearing angles, an assumed 335 kt TAS (true airspeed) and a 0.35° FOV at 2×. At 15 nm (Underwood's estimate) the object moves at about 170 kt. "I do not see any acceleration at all at the end when the lock is lost." Another poster: "the loss is caused by rapid cycling of FOV modes not any movement of the object". — [Metabunk FLIR1 thread p.19](https://www.metabunk.org/threads/2004-uss-nimitz-tic-tac-ufo-flir-footage-flir1.9190/page-19)
- SCU Appendix K itself lists "the accelerations were attributable to artifacts created by the zoom change" as an issue to address (PDF p.229). Appendix J's FLIR1 accelerations are 20–53 g, not 76 g. — [SCU PDF](https://1ad59488-e74b-484c-a673-93655740754d.usrfiles.com/ugd/1ad594_bdf33403d1044939845a00a5bbf6d844.pdf)
- Loeb & Kirkpatrick, draft of 7 Mar 2023. Kirkpatrick was then AARO director. The paper does not name the Nimitz case.
  - Friction "is expected to generate a bright optical fireball, ionization shell and tail". P ≈ ½Aρ_a v³ = 1.5 TW (A/10 m²)(ρ_a/0.3 kg m⁻³)(v/10 km s⁻¹)³ (Eq. 1). L_opt ≈ 150 GW at the same normalisation (Eq. 2). Fireball luminosity scales with inferred distance to the 5th power.
  - "The lack of all these signatures could imply inaccurate distance measurements (and hence derived velocity) for single site sensors without a range gate capability."
  - For FLIR, "determination of the object's motion is limited by the lack of range data". — [Loeb & Kirkpatrick 2023](https://lweb.cfa.harvard.edu/~loeb/LK1.pdf)

**Critiques of the other two cases**
- JAL 1628: on later review, the military radar returns were "dismissed as clutter", and the FAA return was "thought to be a coincidental split image of the aircraft" (NYT, 5 Jan 1987). Philip Klass argued that Jupiter and Mars were in the reported direction (Skeptical Inquirer 1987). — [Wikipedia, JAL 1628 incident, citing NYT and AP](https://en.wikipedia.org/wiki/Japan_Air_Lines_Cargo_Flight_1628_incident)
- Bethune: the paper itself documents the 5–7 mi versus 15 mi inconsistency (Sec. 2.1). — [Knuth et al. 2019](https://pmc.ncbi.nlm.nih.gov/articles/PMC7514271/)

**Formal record and citations**
- Crossref shows no update-to (erratum or correction) relation, only the preprint relation. The is-referenced-by count was 16 when fetched on 2026-10-18. — [Crossref](https://api.crossref.org/works/10.3390/e21100939)
- Semantic Scholar lists about 27 citing records, including:
  - Svozil 2022, multistatic radar for UAP (arXiv:2201.04438).
  - T. Oliver 2023, AIAA "Aerodynamic Interactions and Turbulence Mitigation by UAP".
  - Minami 2023, "Flight Characteristics of UAP … from Propulsion Principle".
  - Szydagis, Knuth et al. 2023, UAPx (Progress in Aerospace Sciences).
  - Knuth 2024, IAU proceedings, "Simulating the characteristics of extra-terrestrial civilizations that encounter Earth".
  - Knuth et al. 2025, Progress in Aerospace Sciences 101097.
  - Powell 2025, World Futures, "Evolving Paradigms in the Search for Advanced Extraterrestrial Intelligence".
  - Zhitnitsky 2025, ball lightning and dark matter.
  - Morgan et al. 2026, Advances in Astronautics, "Field-Coupled Propulsion Diagnostics …".
  - None of these is a rebuttal. — [Semantic Scholar citations API](https://api.semanticscholar.org/graph/v1/paper/DOI:10.3390/e21100939/citations?fields=title,year,authors,venue,externalIds&limit=200)
- The Metabunk thread on Kirkpatrick's 2023 hearing statement has posters "wary" of the paper. That is not a technical critique. — [Metabunk Kirkpatrick thread p.2](https://www.metabunk.org/threads/statement-by-aaro-head-sean-kirkpatrick-on-the-hoc-uap-hearing.13069/page-2)

**Later work by the authors**
- Knuth, Szydagis & Mason slides, "The Flight Characteristics and Physics of UAP" (some slides footed "SCU / AAPC Meeting, Huntsville AL USA 3/17/2019"; the deck was uploaded in 2021):
  - They reuse "28,000 ft → 0 ft in 0.78 s (Kevin Day, RADAR)", "70g to over 5000g", "Mach 60 ≈ 46,000 mph", and "at least 4.3 × 10¹¹ J … (100 tons of TNT)".
  - New slides: "LOW TEMPERATURE IMPLICATIONS", "DISTORTION FIELD", "MULTI-IMAGING" and "WARP DRIVES?" (citing Bobrick & Martire 2021). See Section 4. — [Knuth et al. slides](https://www.altpropulsion.com/wp-content/uploads/2021/08/Kevin-Knuth-UAP-Flight-Characteristics.pdf)
- Szydagis, Knuth et al., "Initial results from the first field expedition of UAPx" (arXiv:2312.00558; Progress in Aerospace Sciences):
  - "there exist hard data that demonstrate unreasonably high speeds (above Mach 40-60) and accelerations (thousands of times g) … without corresponding sonic booms or fireballs" (p.2).
  - "UAPx is a non-profit organization, co-founded by veterans Gary Voorhis and Kevin Day" (p.3). The July 2021 Catalina expedition was triggered by the Nimitz case (p.5). — [arXiv:2312.00558](https://arxiv.org/abs/2312.00558)
- Knuth + 138 co-authors, Powell among them, "The New Science of Unidentified Aerospace-Undersea Phenomena (UAP)" (arXiv:2502.06794 v1 27 Jan 2025, v2 30 Mar 2025, 194 pp; Progress in Aerospace Sciences 2025, article 101097):
  - "hard data that demonstrate unreasonably high speeds (above Mach 40-60) and accelerations (hundreds to thousands of times g) [51–56], without the corresponding sonic booms or fireballs". Ref. 55 is the 2019 paper.
  - New caveat: "However, more data are needed to characterize these anomalous objects and definitively rule out observational errors [59, 60]". Refs. 59–60 are Markowitz 1967 (Science) and Loeb & Kirkpatrick 2023 (p.12).
  - It also cites Knuth's 2023 Sol Foundation talk "The physics of UAPs …" as a summary [107] (p.144). — [arXiv:2502.06794](https://arxiv.org/abs/2502.06794); [Semantic Scholar record, journal and date](https://api.semanticscholar.org/graph/v1/paper/DOI:10.1016/j.paerosci.2025.101097?fields=title,year,venue,publicationDate,journal)
- Powell: book "UFOs: A Scientist Explains What We Know (And Don't Know)", Rowman & Littlefield, 2024, ISBN 9781538173589. His Nimitz content was not checked. — [book listing](https://wordupbooks.com/book/9781538173589)
- Powell and Mick West debated the case on Black Vault Radio Ep. 73 (posted 26 Apr 2021). — [Black Vault](https://www.theblackvault.com/documentarchive/podcast/ep-73-robert-powell-and-mick-west-on-the-nimitz-ufo-encounter/)

### Inferences
- The paper models the 0.78 s with a "conservative 10 %" uncertainty, but the bigger uncertainty is structural. Which altitudes the 0.78 s spans (28k to 0.05k ft, or 80k to 20k ft) is undetermined. So is whether the "drop" is a physical track or a tracker artefact: a track initiation or re-association jump, which radar critics propose. A defensible input would be a mixture over endpoint hypotheses plus an artefact hypothesis, not one Gaussian.
- Two FLIR1 findings point to an overconfident fit (my reading of Table 1; the paper does not state its prior ranges):
  - Model 2's a_z = 99.994 ± 0.005 g with z₀ = 12,193 ± 1 m sits almost exactly at a round 100 g. That is the usual sign of a posterior piled against a uniform-prior edge.
  - logL ≈ −52,000 for 32 frames means very large residuals relative to the assumed noise scale. The Model 4 "exp(1200)" evidence ratio and its ±0.2 g error bar are therefore conditional on a misspecified noise model and are not realistic uncertainties.
- The fixed-pod assumption ("apparent motion … attributable only to the physical motion") is what turns pixel motion into object acceleration. It is exactly the assumption that the West and Metabunk critique (zoom and lock loss) and the warp-sim H3 hypothesis (apparent versus true track) each reject in different ways.
- Independence: Day's radar account is the input to the headline estimate, and Day later co-founded UAPx, in which Knuth participates. UAPx was formed after the paper. The 2019 paper declared no conflict, which was accurate at the time. Witness and analyst are not independent in the later literature.

### Gaps
- No physicist's blog post or formal journal comment specifically rebutting the paper's numbers was found. The critiques are case-level (Metabunk, Metzger, Loeb & Kirkpatrick in general form).
- Underwood, who recorded FLIR1, reportedly told New York Magazine (Dec 2019) that he could not confirm the object accelerated to the left as the video appears to show. This was seen only as a search-result paraphrase of Metabunk posts; nymag.com was not fetchable, so the quote is unverified.
- AARO's own imagery and case pages (aaro.mil) returned 403. That the Nimitz case is "unresolved" is known only from secondary sources and Phillips's 2025 remarks.
- Google Scholar "cited by" could not be queried; Semantic Scholar and Crossref were used instead.
- The BAASS report and the Navy's investigation report were not read.

## 4. How do these numbers relate to relativistic or spacetime explanations, and to warp-sim's H2, H3, T5 and cost diagnostics?

### Takeaway
The 2019 paper contains no general-relativistic or warp-metric discussion. Its only relativity is special-relativistic rocket kinematics for interstellar travel (Eqs. 24–26), and it attributes the observations to "technology, engineering, or physics that we are unfamiliar with". Its key FLIR assumption, that apparent motion equals physical motion, excludes an H3-type explanation by fiat.

Knuth's 2021 slides do raise lensing ("Is this distortion or lensing due to a Gravitational Field???"). They also give a falsifiable warp-metric prediction: an Alcubierre-like craft should show a red-shifted front, a blue-shifted rear and a strongly blue-shifted underside. Both map directly onto warp-sim's frequency-shift layer. Slaight's "heat waves … hot paved road" border is the Nimitz witness detail closest to Lazar claim B9.

### Cited Findings
- The paper's relativity content is Eqs. 24–26, Table 3 and Fig. 7, for interstellar trip times only. Its interpretive line: "these anomalous craft are taking advantage of technology, engineering, or physics that we are unfamiliar with" (Sec. 3). — [Knuth et al. 2019](https://pmc.ncbi.nlm.nih.gov/articles/PMC7514271/)
- The paper assumes the ATFLIR's apparent motion is "attributable only to the physical motion of the UAV" (Sec. 2.4.3). — [Knuth et al. 2019](https://pmc.ncbi.nlm.nih.gov/articles/PMC7514271/)
- Knuth et al. slides:
  - "DISTORTION FIELD: Objects are surrounded by a volume through which background imagery can be seen to be distorted. Is this optical refraction due to a varying index of refraction? Is this distortion or lensing due to a Gravitational Field???" (Aguadilla imagery).
  - "MULTI-IMAGING … In many cases, this appears to be an optical effect … Multiple images can appear and disappear many times a second: Flickering".
  - "LOW TEMPERATURE IMPLICATIONS: The fact that some UAPs are observed to operate at very low temperatures, argues against the hypothesis that these particular objects are warping spacetime in a manner similar to the Alcubierre metric. The Front of a moving object is red-shifted (cooler) The rear … should be blue-shifted (hotter). The bottom of a hovering / flying craft ought to be strongly blue-shifted (appear hotter)." This blueshift is suggested as a possible cause of radiation burns.
  - "WARP DRIVES?" cites Bobrick & Martire 2021, CQG 38 105009. — [Knuth, Szydagis & Mason slides](https://www.altpropulsion.com/wp-content/uploads/2021/08/Kevin-Knuth-UAP-Flight-Characteristics.pdf)
- Slaight: "defined edges" but "a 'fuzzy or wavy looking border around the entire surfaces of the object' … like heat waves … off a hot paved road" (SCU PDF p.13). Fravor (paper Sec. 2.4.2): "instantaneous changes in direction without changing speed". — [SCU PDF](https://1ad59488-e74b-484c-a673-93655740754d.usrfiles.com/ugd/1ad594_bdf33403d1044939845a00a5bbf6d844.pdf); [Knuth et al. 2019](https://pmc.ncbi.nlm.nih.gov/articles/PMC7514271/)
- Lazar claim B9 (JRE-1315, discussing the Fravor case): "or you are seeing through a gravity distortion field … just like you're looking at a hot highway … So it may be making much more gentle moves." Lazar test 5 expects the image to "jump" between positions and make apparent 90° turns while the actual trajectory is gentle. — [lazar-s4-optical-claims.md, B9 and test 5](/Users/erik/conductor/workspaces/warp-sim/port-louis/docs/research/lazar-s4-optical-claims.md)
- warp-sim design:
  - H2: "matter routed around a macroscopic hull by a routing shell or shift field acting on timelike test particles, measured by particle streamlines and the compression-ahead readout", noting that a plain Alcubierre bubble sweeps matter up.
  - H3: "apparent entry, the lensed image crossing the surface while the physical object does not, measured by the apparent-versus-true track".
  - T5: "`apparent_jump_count` of at least one jump above 1 degree at 30 frames per second over a 10 second window, plus `apparent_jump_max` as a reported value".
  - The optional cost term "has weight zero by default so cost never vetoes, it only ranks".
  - The T5 motion model is constant velocity in the comoving frame; "accelerated step motion deferred to milestone 4".
  - The scene "declares the ratio of light-crossing time to metric-change time; far below one selects quasi-static mode". — [warp-sim.md, observation target model, sampled backend, Open Questions](/Users/erik/conductor/workspaces/warp-sim/port-louis/docs/designs/warp-sim.md)
- A secondary 2026 article describes Chad Wanless and Dave Palachik's 2025 proposal of five extra "warp" observables: gravitational lensing, leading-edge vapor cones, oscillation blur, tilted flight and "skipping motion". It also mentions the paper's 5370 g and 46,000 mph "depend heavily on assumptions". Their primary paper was not located. — [AltSci, 29 Aug 2026](https://www.altsci.net/warp-drive-interpretation-of-uap-observables/)
- Loeb & Kirkpatrick's air-friction constraint (Eq. 1) is the conventional-physics benchmark that any H2 routing candidate has to beat. — [Loeb & Kirkpatrick 2023](https://lweb.cfa.harvard.edu/~loeb/LK1.pdf)

### Inferences
- **H3 and the apparent-versus-true track.** Each Nimitz kinematic claim can be restated as an apparent track to be fitted, with the true track a free parameter. The paper's numbers then become what the apparent track must reproduce, not properties of the true motion. Their difficulty differs sharply:
  - *FLIR1 (Model 4)* needs only about 0.06° of apparent displacement over 0.5 s, with about 50 px of curvature. That is a small, weak-field-scale effect at 44 km, if that range is even right. It is also already contested as a zoom and lock artefact. Low bar for H3.
  - *Fravor's "ping-pong" and "gone within a second"*: a velocity reversal at 6 km slant range (from 20,000 ft) or at ½ mile, and a disappearance within 1 s. Disappearance could be met by apparent de-magnification (a routing-shell or cloak-type partial hiding, the T1 machinery) instead of motion to 2–6 mi.
  - *Day's radar drop* is the hardest. My calculation, at a Princeton-to-object range of about 100–130 km: an apparent altitude change of 8.5 km means the return elevation shifts by about 3–4.5° within 0.78 s. Under H3 that requires degree-scale deflection of RF rays passing near the object, a strong-field effect. The same field should then visibly distort the background around the hull for pilots ½ mile to 6 km away, which T4-type `background_displacement_max` would score. Slaight reports only a thin "wavy border", which is a cross-target tension the fit should expose.
  - A radar observer also measures range by round-trip time. Faking about 8.5 km of range needs about 28 µs of extra delay, and a positive-mass Shapiro delay of that size needs roughly 0.1 solar masses. Only exotic shift or lapse geometry is a candidate, and the oracle's travel-time diagnostic can score it.
- **T5.** The design's 1° per frame threshold is a Lazar, naked-eye-at-km-range number. The entire FLIR1 NAR field is 0.7° at 1× and 0.35° at 2×, so no FLIR1 event can pass a 1° threshold. Nimitz T5-type targets need sensor-scaled thresholds in pixels or in fractions of the field of view (see Section 5).
  - SCU's "rifle shot", 91.55 px in 3 frames (about 30 px per frame, about 0.017° per frame at 2×), is the natural apparent-jump event to fit.
  - For the pilots' view at about 1 mi, one 12 m hull length per frame is about 0.43°.
- **H2 (no sonic boom, no rotor wash).** The relevant observables are no rotor-wash pattern under a hull at about 15 m (50 ft) over calm water, and no reported boom, noise or shock at ½ mile during departure (Slaight's "no audible noise").
  - The Day-drop kinematics through unrouted air imply 10¹³–10¹⁴ W of bow-shock dissipation (Section 2, my calculation). H2 candidates must route air parcels so the compression-ahead readout stays near zero. A plain Alcubierre bubble, which sweeps matter up, would fail.
  - The white-water patch (50–100 m) is a disturbance that the paper treats as a separate submerged object. It is a target in its own right for the trans-medium families H1–H3.
- **Knuth's frequency-shift prediction** is a ready-made discriminating target for warp-type candidates. warp-sim's GR overlay already computes frequency shift. A candidate shift-vector lobe or bubble predicts a front-to-rear and top-to-bottom brightness-temperature asymmetry of the hull and of the sky seen through the field in FLIR1. Fravor's "does not emit any IR … plume" and the absence of a reported asymmetry give an upper-bound target, but only after a FLIR radiometric model exists.
- **Cost diagnostics.** The paper's 1.1 TW, 4.3 × 10¹¹ J and 46,000 mph assume 1000 kg and conventional propulsion. They are the "conventional reference cost" a geometric explanation would replace. They fit warp-sim's zero-weight cost slot as context, reported next to the metric's exotic-energy budget from the `curvature` module and never used to veto a fit.
- **Quasi-static versus relativistic.** Every Nimitz speed is non-relativistic: v/c ≈ 6.9 × 10⁻⁵ (Day per Knuth), 1.6 × 10⁻⁴ (Day per SCU), and 1.2 × 10⁻⁶ (FLIR1 Model 4). Light crosses a 100 m field region in 0.33 µs and a 100 km scene in 0.33 ms, against motion timescales of 0.03–1 s. By the design's own ratio rule, every Nimitz target is quasi-static.
  - Accelerated true tracks are a prescribed-worldline problem, β(x − X(t)), not a light-crossing-time problem.
  - Relativistic mode would be needed only if a fitted candidate has an internal shift speed near c, or a horizon. Nothing in the Nimitz observations requires that.
  - The paper's interstellar extrapolation (Table 3) is SR kinematics, not a rendering target.

### Gaps
- No calibrated FLIR1 radiometry (brightness temperature), pod model or noise model exists in public. The thermal-asymmetry target cannot get a numeric value yet.
- Whether "accelerated step motion" in milestone 4 means relativistic time levels or only prescribed worldlines is not settled in the design. The Nimitz case argues for the latter; this is a question for the design owner.

## 5. Draft warp-sim Nimitz scene and observation-target list (PROPOSAL, not results)

### Takeaway
PROPOSAL. A single quasi-static "nimitz-2004-1430L" scene can host about nine targets across four observers (Princeton radar, FastEagle01, FastEagle02, ATFLIR jet) and a 12 m capsule hull, with provenance-tagged variants wherever the sources disagree. The targets cover the 0.78 s endpoints, the size, the CAP distance and time, and the FLIR1 interpretation.

Three targets fit the existing predicate set: shimmer as `background_displacement_max`, disappearance as `apparent_angular_size` or `hull_visible_fraction`, and FLIR1 jumps as `apparent_jump_*` with sensor-scaled thresholds. Three need new predicate types: an `apparent_velocity_reversal_count`, a radar observer with `apparent_track_delta` built from oracle travel time and direction, and test-particle "no-downwash" readouts. None needs relativistic mode.

### Cited Findings
- The design's target structure is "an observer pose (position, time, orientation, field of view, camera model) plus a measurable predicate with a target value or range and a tolerance". The existing predicates are `hull_visible_fraction`, `visibility_map`, `image_count`, `apparent_jump_max`, `apparent_jump_count`, `dark_disc_radius`, `background_displacement_max`, `apparent_angular_size` and `neck_radiance`. The scene format includes "cameras (pinhole, modelled FLIR and phone sensor later)" and "test-particle sets (air, water)". The entity library includes a "tic-tac" hull mesh. — [warp-sim.md](/Users/erik/conductor/workspaces/warp-sim/port-louis/docs/designs/warp-sim.md)
- Observer and hull inputs:
  - Fravor 2023: FE01 at about 15,000 ft, object at about 12,000 ft and about ½ mile ahead at departure, FE02 about 8,000 ft above FE01, merge at 20,000 ft. — [Fravor 2023](https://oversight.house.gov/wp-content/uploads/2023/07/David-Fravor-Statement-for-House-Oversight-Committee.pdf)
  - SCU: hover at about 50 ft above the water, circle about 1 mi across, about 3,000 ft below FE01 mid-engagement, sizes as listed in Section 3 (PDF p.10–13, p.98). — [SCU PDF](https://1ad59488-e74b-484c-a673-93655740754d.usrfiles.com/ugd/1ad594_bdf33403d1044939845a00a5bbf6d844.pdf)
  - ATFLIR: NAR 0.7° at 1× and 0.35° at 2×, about 606 px, 29.97 fps, pod at 5° up and 8° left, 1×-to-2× zoom at frame 16 of the last 32, RWS contact at 33 mi. Range estimates: z₀ = 43,870 m (Model 4), 119,700 m (Model 1). — [Knuth et al. 2019, Sec. 2.4.3, Table 1](https://pmc.ncbi.nlm.nih.gov/articles/PMC7514271/)
  - Other range estimates: SCU 17–22 mi if the object were an F/A-18; West > 50 mi plane; TheCholla tested 15 nm. — [SCU PDF](https://1ad59488-e74b-484c-a673-93655740754d.usrfiles.com/ugd/1ad594_bdf33403d1044939845a00a5bbf6d844.pdf); [Metabunk FLIR1](https://www.metabunk.org/threads/2004-uss-nimitz-tic-tac-ufo-flir-footage-flir1.9190/); [Metabunk p.19](https://www.metabunk.org/threads/2004-uss-nimitz-tic-tac-ufo-flir-footage-flir1.9190/page-19)
  - Radar: Day's drops in two variants (Knuth Δy = −8530 ± 90 m in 0.78 ± 0.08 s; SCU −18,288 m in 0.78 s), the return to 80,000+ ft "in less than a second", and about 100 kt southward drift. — [Knuth et al. 2019, Sec. 2.4.1](https://pmc.ncbi.nlm.nih.gov/articles/PMC7514271/); [SCU PDF p.8, 15, 18](https://1ad59488-e74b-484c-a673-93655740754d.usrfiles.com/ugd/1ad594_bdf33403d1044939845a00a5bbf6d844.pdf)

### Inferences

#### Proposed scene (PROPOSAL; every number traceable to the findings above; placeholders marked TBD)

```yaml
scene: nimitz-2004-1430L            # PROPOSAL, not a result
mode: quasi-static                  # v/c <= 1.6e-4; light-crossing << motion timescales (Sec. 4)
chart: local tangent plane, origin at white-water patch centre (sea level), x=E, y=N, z=up
time: t=0 at FE01 "merge plot" (~1430L per Navy narrative); window 0..600 s (engagement 5-7 min)
environment: clear sky, calm sea (SCU p.8); optional haze layer (Navy narrative "lost ... in haze") as a toggle
hull:
  shape: capsule (tic-tac mesh), white/off-white, no wings/markings/glass
  length_m: 12.2   # 40 ft paper value; sweep 7.6 (25 ft, Navy narrative) .. 17.1 (56 ft, paper narrative)
  diameter_m: 3.0  # 10 ft paper value; sweep 3.0..4.6 (10-15 ft)
  appendages: optional two small ventral stubs (SCU p.10)
  axis_initial: N-S (Fravor 2023)
observers:
  FE01_front_seat:     # Fravor; camera model: human eye, acuity 1/60 deg (sweep to 1/30 deg)
    track: 20,000 ft merge -> clockwise descending circle ~1 mi across -> ~15,000 ft at departure
    look_at: hull
  FE02_high_cover:     # pilot + WSO Slaight; human eye
    track: 20,000 ft orbit (SCU p.11); ~8,000 ft above FE01 at departure (Fravor 2023)
  PRINCETON_SPY1:      # radar observer (NEW camera model: direction + round-trip travel time + frequency shift)
    position: TBD bearing/range from origin; range sweep 60-130 km (SCU: targets across ~100 miles; intercept 60-80 mi SW of Nimitz)
    antenna_height_m: TBD (placeholder 20)
  ATFLIR_1620_jet:     # separate later sortie (launch ~1620L), FLIR1 video
    camera: modelled FLIR, 606 px across 0.7 deg (1x) / 0.35 deg (2x), 29.97 fps, zoom 1x->2x at analysed frame 16
    pointing: 5 deg up, 8 deg left of aircraft axis, fixed for last 32 frames (paper assumption; to be tested)
    target_range_m: free parameter, prior sweep 12,000 .. 120,000 (Table 1 spread; SCU 17-22 mi; West >80 km)
test_particles:
  air: parcels in a 200 m box around hull; water: surface particles over 100 m disc below hover point
true_track_candidates:                # the fit chooses; H3 lets apparent != true
  K_hover: hold at ~15 m (50 ft) above water with small erratic offsets
  K_mirror: clockwise climbing turn to ~3.7 km (12,000 ft); Navy narrative variant: from 1.2 km (4K ft), course 300, 600-700 kt
  K_depart: from ~0.8 km (1/2 mi) ahead of FE01: (a) paper: constant accel 150-550 g south;
            (b) gentle constant-velocity departure (H3); (c) haze loss (conventional baseline)
```

#### Proposed targets (PROPOSAL; values from cited sources, tolerances are my proposals)

| ID | Observer | Predicate | Target value | Tolerance (proposed) | Source of target | Hypothesis tested | Mode |
|---|---|---|---|---|---|---|---|
| N1 | FE01, FE02 at about 6 km slant (20,000 ft over a 15 m hover) | NEW `apparent_velocity_reversal_count` (apparent angular-velocity reversals > 90° within ≤ 2 frames at 30 fps) over 60 s | ≥ 3 | ± 1 (one-sided) | "instantaneous changes in direction without changing speed" (paper 2.4.2); "ping pong ball" (SCU p.10) | H3/T5 versus real erratic motion | quasi-static |
| N1b | same | NEW `apparent_speed_ratio` across each reversal | 1.0 | ± 0.2 | "without changing speed" | same | quasi-static |
| N2 | FE01 at about 15,000 ft, object about 805 m ahead | time for `apparent_angular_size` (minor axis, initially 3.05 m/805 m ≈ 0.22°) to fall below acuity (1/60°) | 1 s | ≤ 2 s (one-sided; paper prior 1 ± 1 s) | Fravor 2023; paper 2.4.2; "split second" (Slaight) | real departure (150–550 g) versus apparent de-magnification or routing (T1-type) versus haze | quasi-static |
| N2b | FE02 about 8,000 ft above FE01 | same as N2, simultaneous with N2 | loss within the same 1–2 s | ± 1 s | "Our wingman … also lost visual" (Fravor 2023) | multi-viewpoint consistency (penalises lens-only fits that hide from one viewpoint only) | quasi-static |
| N3 | FE02, 20,000 ft | `background_displacement_max` in an annulus from the rim out to 0.5 hull widths | 1–6 arcmin (visible shimmer, edges still "defined") | factor 2 | Slaight "fuzzy or wavy looking border … heat waves" (SCU p.13); Lazar B9 | weak rim lensing (H3 family) | quasi-static |
| N3b | same | `background_displacement_max` beyond 2 hull widths, plus `image_count` | 0, and 1 image | ± 1 arcmin; exact | no wider distortion or doubling reported | rules out strong lenses (constrains N5-H3) | quasi-static |
| N4 | test particles (air, water) under hover at 15 m | NEW `surface_downwash_speed` (max induced surface-parcel speed) | ≤ 1 m/s | one-sided | "no Rotor wash" (Fravor 2023); calm sea, no whitecaps; paper 2.4.2 | H2 routing versus reaction lift | quasi-static (timelike test particles) |
| N4b | air parcels during K_depart | design's compression-ahead readout | ≈ 0 (no shock) | TBD threshold | "no audible noise or sound" (Slaight); paper's "no sonic booms" (generic) | H2 | quasi-static |
| N5 | PRINCETON_SPY1 | NEW `apparent_track_delta` (apparent altitude change between dwells, from return direction plus oracle round-trip time) | variant A: −8530 m in 0.78 s; variant B: −18,288 m in 0.78 s | A: ± 90 m, ± 0.08 s (paper); B: ± 10 % (proposed) | paper 2.4.1 (Day, pers. comm.); SCU 3.1 and App. G (Day's notes) | H3 on radar (needs degree-scale RF deflection, see Sec. 4) versus real descent versus tracker artefact (outside warp-sim) | quasi-static |
| N6 | ATFLIR, last 32 frames | `apparent_jump_count` with threshold 30 px per frame at 2× (≈ 0.017°) | ≥ 1 (SCU "rifle shot", 91.55 px in 3 frames, frames 2155–2157) | exact | SCU App. K (PDF p.229–236) | T5 analogue with a sensor-scaled threshold | quasi-static |
| N6b | same | `apparent_jump_max` and the per-frame right-edge track x(t), as an RMS residual against a re-extracted track | two competing target curves: Knuth Model 4 (Fig. 6D: about 0.057° ≈ 49 px at 1× over 15 frames, then constant velocity) versus West/Metabunk (constant angular rate after zoom rescaling) | 1 px RMS (proposed) | paper Table 1 and Fig. 6; Metabunk | H3 (apparent acceleration, gentle true track) versus real 76 g versus camera artefact | quasi-static |
| N7 | PRINCETON_SPY1 | `apparent_jump_count` on the radar track: a reappearance ≥ 64 km away (40 mi; 60 mi variant 97 km) with no intermediate track | ≥ 1 within ≤ 60 s (Fravor 2023); ≤ 120 s variant (SCU p.12) | exact | Fravor 2023; paper 2.4.2 ("not observed on radar moving") | H3 or radar artefact versus real transit at ≥ 1.6 km/s (≥ 0.54 km/s for the 40 mi, 2 min variant) | quasi-static |
| N8 | ATFLIR | frequency-shift overlay: hull front-to-rear and underside brightness-temperature asymmetry | none visible ("no IR plume") | TBD; needs a FLIR radiometric model | Knuth slides "LOW TEMPERATURE IMPLICATIONS"; Fravor 2023 | discriminates Alcubierre-type candidates | quasi-static |
| C1 | all | zero-weight cost readouts | conventional reference: E ≥ 4.3 × 10¹¹ J, P_peak ≈ 1.1 × 10¹² W (1000 kg; × 14.55 at 14,550 kg); unrouted-air bow shock ≈ 2.5 × 10¹³ W end-on (my L-K calculation); versus metric exotic-energy budget | n/a (ranks only) | paper Sec. 2.4.1 and 3, Eq. 15; Loeb & Kirkpatrick Eq. 1 | cost diagnostics | n/a |

#### Notes on the proposal
- **Provenance flags.** Each target carries its source tier: instrument (N6 and N6b from FLIR1), contemporaneous Navy narrative, later testimony, or single-witness recollection (N5, N7). The fit report should show that a candidate "fits N5 variant A only" instead of merging the variants.
- **Which hypotheses each target separates.**
  - N2 and N2b separate three explanations for "gone within a second": real high-g departure (paper), apparent minification or partial cloaking (routing-shell machinery from T1), and haze (the Navy narrative). Haze is a conventional baseline outside warp-sim's GR scope, but it should be listed as an alternative explanation.
  - N3 and N3b against N5 is the most informative pair. A field strong enough to fake N5's radar drop would violate N3b for the pilots.
  - N6 and N6b test the paper's fixed-pod assumption directly. They need a per-frame re-extraction of FLIR1 from the NAVAIR FOIA release, because the paper does not publish its data.
- **Relativistic versus quasi-static.** No target needs relativistic mode (Section 4). Accelerated true tracks (K_depart (a), K_mirror) need prescribed-worldline motion, which the design currently defers to milestone 4. The milestone-3 T5 motion model (constant velocity in the comoving frame) already covers the H3 variant, in which the true track is gentle (K_depart (b)).
- **Scope gaps against the current design.** A radar observer model is new: direction plus round-trip travel time plus Doppler, all available from the oracle's null geodesics and travel-time and frequency-shift diagnostics. So are the reversal and downwash predicates. A FLIR sensor model with zoom states is already planned ("modelled FLIR … later").

### Gaps
- No public positions for USS Princeton relative to the intercept point, no SPY-1 parameters (update rate, beam width, elevation accuracy), and no per-frame ATFLIR range or angles. The N5 and N7 poses and the N6b curves need placeholders until better data exist.
- The per-frame FLIR1 track must be re-extracted. Neither Knuth's Fig. 6 data nor SCU's frame-by-frame measurements are public; SCU says they are "available from SCU on request" (PDF p.229).
- Hull IR signature and FLIR radiometry are unknown, so N8 has no numeric tolerance.
- The tolerances in the table are proposals, not values from any source.
