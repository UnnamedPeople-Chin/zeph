use super::*;
use crate::archive::tests::build_test_zip;

const RELS: &str = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Id="rId1" Type="http://x/hyperlink" Target="https://example.com" TargetMode="External"/>
<Relationship Id="rIdBad" Type="http://x/hyperlink" Target="javascript:alert(1)" TargetMode="External"/>
<Relationship Id="rId2" Type="http://x/image" Target="media/logo.png"/>
<Relationship Id="rId3" Type="http://x/image" Target="media/old.emf"/>
<Relationship Id="rHdr" Type="http://x/header" Target="header1.xml"/>
<Relationship Id="rFtr" Type="http://x/footer" Target="footer1.xml"/>
</Relationships>"#;

/// Parses a document from its body and any other parts.
fn read(body: &str, parts: &[(&str, &str)]) -> DocxDocument {
    let path = std::env::temp_dir().join(format!(
        "zeph-docx-{}-{:?}.docx",
        std::process::id(),
        std::thread::current().id()
    ));
    let doc = format!(
        r#"<w:document xmlns:w="w" xmlns:r="r" xmlns:a="a" xmlns:mc="mc" xmlns:wp="wp"><w:body>{body}</w:body></w:document>"#
    );
    let mut files = vec![
        ("word/_rels/document.xml.rels", RELS.as_bytes(), true),
        ("word/document.xml", doc.as_bytes(), true),
        (
            "word/media/logo.png",
            b"\x89PNG\r\n\x1a\n123".as_slice(),
            false,
        ),
    ];
    files.extend(parts.iter().map(|(n, c)| (*n, c.as_bytes(), true)));
    std::fs::write(&path, build_test_zip(&files)).unwrap();
    let out = parse_docx(&path).unwrap();
    let _ = std::fs::remove_file(&path);
    out
}

fn para(b: &DocBlock) -> &DocParagraph {
    match b {
        DocBlock::Paragraph(p) | DocBlock::Heading { para: p, .. } => p,
        other => panic!("not a paragraph: {other:?}"),
    }
}

fn text(b: &DocBlock) -> String {
    para(b).runs.iter().map(|r| r.text.as_str()).collect()
}

fn table(b: &DocBlock) -> &DocTable {
    match b {
        DocBlock::Table(t) => t,
        other => panic!("not a table: {other:?}"),
    }
}

fn p(props: &str, words: &str) -> String {
    format!("<w:p><w:pPr>{props}</w:pPr><w:r><w:t>{words}</w:t></w:r></w:p>")
}

#[test]
fn headings_links_pictures_and_tables() {
    let doc = read(
        r#"<w:p><w:pPr><w:pStyle w:val="Judul1"/></w:pPr><w:r><w:t>Agenda &amp; Notes</w:t></w:r></w:p>
<w:p><w:r><w:rPr><w:b/></w:rPr><w:t>Bold</w:t></w:r><w:hyperlink r:id="rId1"><w:r><w:t> link</w:t></w:r></w:hyperlink><w:hyperlink r:id="rIdBad"><w:r><w:t> safe</w:t></w:r></w:hyperlink></w:p>
<w:p><w:r><a:blip r:embed="rId2"/></w:r></w:p>
<w:p><w:r><w:drawing><wp:inline><wp:extent cx="1270000" cy="635000"/><wp:docPr id="1" descr="Logo"/><a:blip r:embed="rId3"/></wp:inline></w:drawing></w:r></w:p>
<w:tbl><w:tr><w:tc><w:p><w:r><w:t>Cell 1</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Cell 2</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
        &[(
            "word/styles.xml",
            r#"<w:styles><w:style w:type="paragraph" w:styleId="Judul1"><w:name w:val="heading 1"/></w:style></w:styles>"#,
        )],
    );
    assert!(!doc.truncated);
    assert!(matches!(&doc.blocks[0], DocBlock::Heading { level: 1, .. }));
    assert_eq!(text(&doc.blocks[0]), "Agenda & Notes");
    let runs = &para(&doc.blocks[1]).runs;
    assert!(runs[0].bold);
    assert_eq!(runs[1].href.as_deref(), Some("https://example.com"));
    assert_eq!((runs[2].text.as_str(), &runs[2].href), (" safe", &None));
    let DocBlock::Images { images, .. } = &doc.blocks[2] else {
        panic!("{:?}", doc.blocks[2]);
    };
    assert!(images[0].data_url.starts_with("data:image/png;base64,"));
    // A format that cannot be shown keeps its place and its name.
    let DocBlock::Images { images, .. } = &doc.blocks[3] else {
        panic!("{:?}", doc.blocks[3]);
    };
    assert_eq!(
        (images[0].data_url.as_str(), images[0].alt.as_str()),
        ("", "Logo")
    );
    assert_eq!(
        (images[0].width_pt, images[0].height_pt),
        (Some(100.0), Some(50.0))
    );
    let t = table(&doc.blocks[4]);
    assert_eq!(text(&t.rows[0][1].blocks[0]), "Cell 2");
    assert!(no_edges(&t.rows[0][0].borders));
    assert_eq!(t.pad, [0.0, 5.4, 0.0, 5.4]);
}

#[test]
fn formal_letter_with_header_table_tabs_and_hidden_xml() {
    let header = r#"<w:hdr xmlns:w="w" xmlns:r="r" xmlns:a="a"><w:tbl>
<w:tblPr><w:tblBorders><w:top w:val="none"/><w:bottom w:val="single" w:sz="24"/><w:insideH w:val="none"/></w:tblBorders></w:tblPr>
<w:tr><w:tc><w:tcPr><w:vMerge w:val="restart"/></w:tcPr><w:p><w:r><a:blip r:embed="rLogo"/></w:r></w:p></w:tc>
<w:tc><w:tcPr><w:gridSpan w:val="2"/></w:tcPr><w:p><w:pPr><w:pStyle w:val="Kop"/><w:pBdr><w:bottom w:val="double"/></w:pBdr></w:pPr><w:r><w:t>PANITIA KEGIATAN</w:t></w:r></w:p></w:tc></w:tr>
<w:tr><w:tc><w:tcPr><w:vMerge/></w:tcPr><w:p/></w:tc><w:tc><w:p><w:r><w:t>Sub 1</w:t></w:r></w:p></w:tc><w:tc><w:p/></w:tc></w:tr>
</w:tbl></w:hdr>"#;
    let doc = read(
        r#"<w:p><w:pPr><w:tabs><w:tab w:val="clear" w:pos="720"/><w:tab w:val="right" w:pos="8640"/><w:tab w:val="left" w:pos="2160"/></w:tabs></w:pPr>
<w:r><w:t>Yth. </w:t></w:r><w:r><w:instrText>PAGE \* MERGEFORMAT</w:instrText></w:r><w:del><w:r><w:delText>SALAH</w:delText></w:r></w:del>
<mc:AlternateContent><mc:Choice><w:drawing><w:txbxContent><w:p><w:r><w:t>Kotak</w:t></w:r></w:p></w:txbxContent></w:drawing></mc:Choice><mc:Fallback><w:p><w:r><w:t>DUPLIKAT</w:t></w:r></w:p></mc:Fallback></mc:AlternateContent>
<w:r><w:t>Pimpinan</w:t></w:r></w:p>
<w:sectPr><w:headerReference w:type="default" r:id="rHdr"/></w:sectPr>"#,
        &[
            (
                "word/styles.xml",
                r#"<w:styles><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Times New Roman"/><w:sz w:val="24"/></w:rPr></w:rPrDefault></w:docDefaults>
<w:style w:type="paragraph" w:styleId="Kop"><w:pPr><w:jc w:val="center"/></w:pPr><w:rPr><w:b/><w:color w:val="1B4F72"/></w:rPr></w:style></w:styles>"#,
            ),
            (
                "word/settings.xml",
                r#"<w:settings><w:defaultTabStop w:val="708"/></w:settings>"#,
            ),
            ("word/header1.xml", header),
            (
                "word/_rels/header1.xml.rels",
                r#"<Relationships><Relationship Id="rLogo" Type="http://x/image" Target="media/logo.png"/></Relationships>"#,
            ),
        ],
    );
    assert_eq!(doc.default_font.as_deref(), Some("Times New Roman"));
    assert_eq!(doc.default_family, Some("serif"));
    assert_eq!((doc.default_size_pt, doc.default_tab_stop_pt), (12.0, 35.4));
    let t = table(&doc.header[0]);
    assert_eq!((t.rows.len(), t.rows[0].len(), t.rows[1].len()), (2, 2, 2));
    assert_eq!((t.rows[0][0].row_span, t.rows[0][1].col_span), (2, 2));
    assert!(
        matches!(&t.rows[0][0].blocks[0], DocBlock::Images { images, .. } if images.len() == 1)
    );
    assert_eq!(t.rows[1][0].borders[2], "3pt solid #000000");
    assert_eq!(t.rows[0][1].borders[2], "");
    let kop = para(&t.rows[0][1].blocks[0]);
    assert_eq!(kop.align, Some("center"));
    assert!(kop.borders[2].contains("double"));
    assert_eq!(kop.runs[0].color.as_deref(), Some("#1B4F72"));
    assert_eq!(text(&doc.blocks[0]), "Yth. Pimpinan");
    let tabs: Vec<(f32, &str)> = para(&doc.blocks[0])
        .tabs
        .iter()
        .map(|t| (t.pos_pt, t.align))
        .collect();
    assert_eq!(tabs, [(108.0, "left"), (432.0, "right")]);
    assert_eq!(text(&doc.blocks[1]), "Kotak");
}

const NUMBERING: &str = r#"<w:numbering>
<w:abstractNum w:abstractNumId="0">
<w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1."/><w:pPr><w:ind w:left="720" w:hanging="360"/></w:pPr></w:lvl>
<w:lvl w:ilvl="1"><w:start w:val="1"/><w:numFmt w:val="lowerLetter"/><w:lvlText w:val="%1%2)"/></w:lvl></w:abstractNum>
<w:abstractNum w:abstractNumId="1"><w:lvl w:ilvl="0"><w:numFmt w:val="bullet"/><w:lvlText w:val="&#xF0B7;"/><w:rPr><w:rFonts w:ascii="Symbol"/></w:rPr></w:lvl></w:abstractNum>
<w:abstractNum w:abstractNumId="2"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="upperRoman"/><w:pStyle w:val="Bab"/><w:lvlText w:val="BAB %1"/></w:lvl></w:abstractNum>
<w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>
<w:num w:numId="2"><w:abstractNumId w:val="0"/><w:lvlOverride w:ilvl="0"><w:startOverride w:val="7"/></w:lvlOverride></w:num>
<w:num w:numId="3"><w:abstractNumId w:val="1"/></w:num>
<w:num w:numId="4"><w:abstractNumId w:val="2"/></w:num></w:numbering>"#;

#[test]
fn numbers_go_on_past_tables_and_count_their_levels() {
    let item = |num: u8, level: u8, words: &str| {
        let props =
            format!(r#"<w:numPr><w:ilvl w:val="{level}"/><w:numId w:val="{num}"/></w:numPr>"#);
        p(&props, words)
    };
    let body = [
        item(1, 0, "Oktober"),
        "<w:tbl><w:tr><w:tc><w:p/></w:tc></w:tr></w:tbl>".into(),
        item(1, 0, "November"),
        item(1, 1, "anak"),
        item(1, 1, "anak"),
        item(1, 0, "Desember"),
        item(1, 1, "anak"),
        item(2, 0, "mulai lagi"),
        item(2, 0, "lanjut"),
        item(3, 0, "butir"),
        p(r#"<w:pStyle w:val="Bab"/>"#, "Pendahuluan"),
        p(r#"<w:pStyle w:val="Bab"/>"#, "Isi"),
        p(
            r#"<w:pStyle w:val="Bab"/><w:numPr><w:numId w:val="0"/></w:numPr>"#,
            "Tanpa",
        ),
    ];
    let doc = read(
        &body.concat(),
        &[
            ("word/numbering.xml", NUMBERING),
            (
                "word/styles.xml",
                r#"<w:styles><w:style w:type="paragraph" w:styleId="Bab"><w:pPr><w:numPr><w:numId w:val="4"/></w:numPr></w:pPr></w:style></w:styles>"#,
            ),
        ],
    );
    let labels: Vec<&str> = doc
        .blocks
        .iter()
        .filter(|b| !matches!(b, DocBlock::Table(_)))
        .map(|b| para(b).label.as_ref().map_or("-", |l| l.text.as_str()))
        .collect();
    assert_eq!(
        labels,
        ["1.", "2.", "2a)", "2b)", "3.", "3a)", "7.", "8.", "•", "BAB I", "BAB II", "-"]
    );
    let first = para(&doc.blocks[0]);
    assert_eq!((first.left_pt, first.first_pt), (36.0, -18.0));
}

#[test]
fn pages_break_where_word_broke_them_and_keep_their_size() {
    let sect = |w: u32, h: u32, more: &str| {
        format!(
            r#"<w:sectPr><w:pgSz w:w="{w}" w:h="{h}"/><w:pgMar w:top="1440" w:right="1134" w:bottom="1440" w:left="1701"/>{more}</w:sectPr>"#
        )
    };
    let body = [
        p("", "satu"),
        r#"<w:p><w:r><w:t>dua</w:t></w:r><w:r><w:lastRenderedPageBreak/><w:t>lanjutan</w:t></w:r></w:p>"#.into(),
        r#"<w:p><w:r><w:br w:type="page"/></w:r></w:p>"#.into(),
        r#"<w:p><w:r><w:lastRenderedPageBreak/><w:t>tiga</w:t></w:r></w:p>"#.into(),
        format!("<w:p><w:pPr>{}</w:pPr></w:p>", sect(11906, 16838, "")),
        p("", "mendatar"),
        sect(16838, 11906, ""),
    ];
    let doc = read(&body.concat(), &[]);
    let shape: Vec<String> = doc
        .blocks
        .iter()
        .map(|b| match b {
            DocBlock::PageBreak => "|".into(),
            DocBlock::Section(s) => format!("{}x{}", s.width_pt, s.height_pt),
            b => text(b),
        })
        .collect();
    assert_eq!(
        shape,
        [
            "satu",
            "dua",
            "|",
            "lanjutan",
            "|",
            "tiga",
            "",
            "595.3x841.9",
            "|",
            "mendatar",
            "841.9x595.3"
        ]
    );
    assert!(para(&doc.blocks[1]).continues);
    let DocBlock::Section(s) = &doc.blocks[7] else {
        unreachable!()
    };
    assert_eq!(s.margins, [72.0, 56.7, 72.0, 85.05]);
}

#[test]
fn a_table_that_word_split_is_split_here_too() {
    let row = |first: &str| {
        format!("<w:tr><w:tc><w:p><w:r>{first}<w:t>x</w:t></w:r></w:p></w:tc></w:tr>")
    };
    let rows = [row(""), row("<w:lastRenderedPageBreak/>"), row("")].concat();
    let doc = read(
        &format!(r#"<w:tbl><w:tblGrid><w:gridCol w:w="2000"/></w:tblGrid>{rows}</w:tbl>"#),
        &[],
    );
    assert_eq!(table(&doc.blocks[0]).rows.len(), 1);
    assert_eq!(doc.blocks[1], DocBlock::PageBreak);
    assert_eq!(table(&doc.blocks[2]).rows.len(), 2);
    assert_eq!(table(&doc.blocks[2]).cols, [100.0]);
}

#[test]
fn page_numbers_are_fields_and_page_one_may_differ() {
    let footer = r#"<w:ftr><w:p><w:r><w:t xml:space="preserve">Halaman </w:t></w:r><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText> PAGE </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>1</w:t></w:r><w:r><w:t>2</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r><w:r><w:t xml:space="preserve"> dari </w:t></w:r><w:fldSimple w:instr="NUMPAGES"><w:r><w:t>9</w:t></w:r></w:fldSimple></w:p></w:ftr>"#;
    let doc = read(
        r#"<w:p/><w:sectPr><w:footerReference w:type="default" r:id="rFtr"/><w:titlePg/></w:sectPr>"#,
        &[("word/footer1.xml", footer)],
    );
    let runs: Vec<(&str, Option<&str>)> = para(&doc.footer[0])
        .runs
        .iter()
        .map(|r| (r.text.as_str(), r.field))
        .collect();
    assert_eq!(
        runs,
        [
            ("Halaman ", None),
            ("1", Some("page")),
            (" dari ", None),
            ("9", Some("pages"))
        ]
    );
    assert_eq!(doc.first_footer, Some(Vec::new()));
}

#[test]
fn spacing_comes_from_the_styles_and_zero_means_zero() {
    let styles = r#"<w:styles><w:docDefaults><w:pPrDefault><w:pPr><w:spacing w:after="200" w:line="276" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults>
<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:pPr><w:ind w:left="400"/></w:pPr></w:style>
<w:style w:type="paragraph" w:styleId="Rapat"><w:basedOn w:val="Normal"/><w:pPr><w:contextualSpacing/><w:jc w:val="both"/></w:pPr></w:style>
<w:style w:type="character" w:styleId="Kuat"><w:rPr><w:b/><w:color w:val="FF0000"/></w:rPr></w:style></w:styles>"#;
    let rapat = r#"<w:pStyle w:val="Rapat"/>"#;
    let body = [
        p("", "biasa"),
        p(r#"<w:spacing w:after="0" w:line="360" w:lineRule="exact"/><w:ind w:left="0"/>"#, "nol"),
        p(rapat, "a"),
        p(rapat, "b"),
        r#"<w:p><w:r><w:rPr><w:rStyle w:val="Kuat"/><w:b w:val="0"/><w:vertAlign w:val="superscript"/><w:highlight w:val="yellow"/><w:caps/></w:rPr><w:t>x</w:t><w:noBreakHyphen/><w:sym w:font="Wingdings" w:char="F0FC"/></w:r><w:r><w:rPr><w:vanish/></w:rPr><w:t>rahasia</w:t></w:r></w:p>"#.into(),
    ];
    let doc = read(&body.concat(), &[("word/styles.xml", styles)]);
    let at = |i: usize| para(&doc.blocks[i]);
    assert_eq!(
        (at(0).after_pt, at(0).line, at(0).left_pt),
        (10.0, Some(1.15), 20.0)
    );
    assert_eq!(
        (at(1).after_pt, at(1).line_pt, at(1).left_pt),
        (0.0, Some(18.0), 0.0)
    );
    assert_eq!((at(2).after_pt, at(3).after_pt), (0.0, 10.0));
    assert_eq!(at(2).align, Some("justify"));
    let run = &at(4).runs[0];
    assert_eq!(text(&doc.blocks[4]), "x\u{2011}✓");
    assert_eq!(
        (run.bold, run.vert, run.caps),
        (false, Some("super"), Some("all"))
    );
    assert_eq!(run.color.as_deref(), Some("#FF0000"));
    assert_eq!(run.highlight.as_deref(), Some("#FFFF00"));
}

#[test]
fn table_styles_draw_borders_and_shade_rows() {
    let styles = r#"<w:styles><w:style w:type="table" w:styleId="Grid"><w:tblPr><w:tblBorders><w:top w:val="single" w:sz="8" w:color="FF0000"/><w:insideH w:val="single" w:sz="4"/><w:insideV w:val="single" w:sz="4"/></w:tblBorders><w:tblCellMar><w:left w:w="200"/></w:tblCellMar></w:tblPr>
<w:tblStylePr w:type="firstRow"><w:rPr><w:b/></w:rPr><w:tcPr><w:shd w:fill="DDDDDD"/></w:tcPr></w:tblStylePr></w:style></w:styles>"#;
    let cell = |props: &str| format!("<w:tc><w:tcPr>{props}</w:tcPr>{}</w:tc>", p("", "x"));
    let none = r#"<w:tcBorders><w:right w:val="nil"/></w:tcBorders><w:vAlign w:val="center"/>"#;
    let doc = read(
        &format!(
            r#"<w:tbl><w:tblPr><w:tblStyle w:val="Grid"/><w:jc w:val="center"/><w:tblLook w:val="04A0"/></w:tblPr><w:tr>{}{}</w:tr><w:tr>{}{}</w:tr></w:tbl>"#,
            cell(none),
            cell(""),
            cell(""),
            cell("")
        ),
        &[("word/styles.xml", styles)],
    );
    let t = table(&doc.blocks[0]);
    assert_eq!((t.align, t.pad[3]), (Some("center"), 10.0));
    let line = "0.5pt solid #000000";
    assert_eq!(t.rows[0][0].borders, ["1pt solid #FF0000", "", line, ""]);
    assert_eq!(t.rows[1][1].borders, [line, "", "", line]);
    assert_eq!(t.rows[0][0].bg.as_deref(), Some("#DDDDDD"));
    assert_eq!(t.rows[0][0].valign, Some("middle"));
    assert!(para(&t.rows[0][0].blocks[0]).runs[0].bold);
    assert!(t.rows[1][0].bg.is_none());
}

#[test]
fn footnotes_carry_their_text() {
    let doc = read(
        r#"<w:p><w:r><w:t>Isi</w:t><w:footnoteReference w:id="2"/></w:r></w:p>"#,
        &[(
            "word/footnotes.xml",
            r#"<w:footnotes><w:footnote w:id="2"><w:p><w:r><w:footnoteRef/><w:t> Sumber: buku.</w:t></w:r></w:p></w:footnote></w:footnotes>"#,
        )],
    );
    let note = &para(&doc.blocks[0]).runs[1];
    assert_eq!((note.text.as_str(), note.vert), ("1", Some("super")));
    assert_eq!(note.note.as_deref(), Some("Sumber: buku."));
}
