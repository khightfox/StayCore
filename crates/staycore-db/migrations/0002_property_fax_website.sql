-- STAYCORE Migration 0002: Add fax and website columns to properties for official invoices/letterheads.

ALTER TABLE properties ADD COLUMN fax TEXT;
ALTER TABLE properties ADD COLUMN website TEXT;
