-- STAYCORE Migration v3: Extended hotel guest registration card profile fields.
ALTER TABLE guests ADD COLUMN salutation TEXT;
ALTER TABLE guests ADD COLUMN gender TEXT;
ALTER TABLE guests ADD COLUMN date_of_birth TEXT;
ALTER TABLE guests ADD COLUMN alt_phone TEXT;
ALTER TABLE guests ADD COLUMN company_name TEXT;
ALTER TABLE guests ADD COLUMN emergency_contact_name TEXT;
ALTER TABLE guests ADD COLUMN emergency_contact_phone TEXT;
ALTER TABLE guests ADD COLUMN vehicle_plate_no TEXT;
ALTER TABLE guests ADD COLUMN room_preference TEXT;
