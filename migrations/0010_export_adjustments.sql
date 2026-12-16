-- A Back-dated adjustment goes out once, in the Export of a later Pay period (#193): each Export
-- keeps which pay rates it carried as adjustment lines. 0001's note on pay_rate is looser than the
-- rule: back-dated means its period had been exported when the rate was entered (GLOSSARY).
alter table payroll_export
    add column adjustments uuid[] not null default '{}';
